//! Making a link: sending a shot to the place that keeps it, and what's done with the answer. Nothing goes there unless somebody
//! chose a place and pressed the button, or turned on that it happens by itself.

use super::*;
use snap::share::{self, Accounts, Life, Link, Place, Undo, custom::Custom, web::Ask};
use std::sync::atomic::Ordering::Relaxed;

/// The shot a link is for, and how it was asked for.
pub(super) struct Sent {
    pub picture: Arc<RgbaImage>,
    pub app: String,
    pub how: How,
    /// How often the clipboard had changed when it was asked for.
    pub copies: u32,
    /// Whether there's a picture that can go on the clipboard with it: a recording can't, and from the list only the file is known.
    pub whole: bool,
    pub game: bool,
    /// When the link ends, or nought.
    pub ends: u64,
}

/// How a link was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// Somebody pressed the button, so they're waiting for it.
    Asked,
    /// It's made after each shot, and that one is on the clipboard already or not.
    After { copied: bool },
}

/// The places while they're being set up: what's typed only counts once it's kept.
pub struct Desk {
    pub place: Place,
    pub now: Accounts,
    pub kept: Accounts,
    pub testing: bool,
}

/// Which ending of the ones Snap makes a file has.
fn ending(file: &Path) -> Option<&'static str> {
    ["png", "jpg", "gif", "mp4"].into_iter().find(|one| file.extension().is_some_and(|now| now.eq_ignore_ascii_case(one)))
}

/// The file to send, and its ending. A picture that's too big as it is becomes a JPG.
fn bytes_of(taken: &Taken, prefs: &Prefs, place: Place) -> Result<(Vec<u8>, &'static str), String> {
    let opens = "That file can’t be opened";
    let there = taken.saved.as_deref().and_then(|file| Some((file, ending(file)?)));
    let too_big = |most: usize| Err(format!("Too big for {}: {} MB is the most", place.name(), most >> 20));
    if let Some((file, ending)) = there
        && ending != "png"
        && std::fs::metadata(file).is_ok_and(|about| about.len() > place.most(ending).unwrap_or(usize::MAX) as u64)
    {
        // Before a gigabyte is read for nothing.
        return too_big(place.most(ending)?);
    }
    let (mut bytes, mut ending) = match there {
        Some((_, ending)) if place.most(ending).is_err() => return Err(place.most(ending).unwrap_err()),
        Some((file, ending)) if let Ok(Some(bytes)) = snap::disk::read(file) => (bytes, ending),
        // From the list only the file is known.
        _ if taken.reel.is_some() || taken.picture.is_empty() => return Err(opens.into()),
        _ => (encode(&taken.picture, prefs.format, prefs.quality)?, if prefs.format == Format::Png { "png" } else { "jpg" }),
    };
    if ending == "png" && bytes.len() > place.most(ending)? {
        let picture = image::load_from_memory(&bytes).map_err(|_| opens)?.to_rgba8();
        (bytes, ending) = (encode(&picture, Format::Jpg, prefs.quality)?, "jpg");
    }
    if ending == "png" && prefs.link_small && place.takes_webp()
        && let Some(less) = image::load_from_memory(&bytes).ok().and_then(|picture| snap::small::webp(&picture.to_rgba8()))
        && less.len() < bytes.len()
    {
        (bytes, ending) = (less, "webp");
    }
    let most = place.most(ending)?;
    if bytes.len() > most { too_big(most) } else { Ok((bytes, ending)) }
}

/// The keys as they are on the disk, still locked.
fn locked(file: &Path) -> Result<Option<Vec<u8>>, String> {
    snap::disk::read(file).map_err(|_| "Your keys can’t be opened right now. Try again in a moment".into())
}

fn accounts(machine: &dyn Machine, file: &Path) -> Result<Accounts, String> {
    unlocked(machine, locked(file)?)
}

fn unlocked(machine: &dyn Machine, locked: Option<Vec<u8>>) -> Result<Accounts, String> {
    let Some(locked) = locked else { return Ok(Accounts::default()) };
    serde_json::from_slice(&machine.unlock(&locked)?).map_err(|_| "Your keys can’t be read any more. Paste them again".into())
}

/// Sends a small made-up picture, looks if its link works, and takes it away again if that's possible.
fn try_out(machine: &dyn Machine, all: &Accounts, place: Place, now: u64) -> Result<String, String> {
    let picture = RgbaImage::from_fn(320, 200, |x, y| {
        let sun = (f64::from(x) - 214.0).hypot(f64::from(y) - 70.0) < 26.0;
        image::Rgba(if sun { [0xFF, 0xC7, 0x5C, 255] } else if y > 130 { [0x34, 0xA8, 0x73, 255] } else { [0x3F, 0x82 + (y / 3) as u8, 0xEE, 255] })
    });
    let bytes = encode(&picture, Format::Png, 100)?;
    let (ask, name) = all.send(place, bytes.clone(), "png", Life::Moment, now)?;
    let link = all.answer(place, &ask.url, &name, &machine.send(&ask, &|_| {})?)?;
    // With an address of one's own it's easy to get everything right but where the links go.
    let looks = matches!(place, Place::Storage | Place::Custom) && share::web::address(&link.url).is_ok();
    let seen = looks.then(|| machine.send(&Ask { method: "GET".into(), url: link.url.clone(), ..Default::default() }, &|_| {}));
    let gone = match all.undo(&link, now) {
        Ok(Undo::Ask(ask)) => machine.send(&ask, &|_| {}).is_ok_and(|answer| share::is_gone(&answer)),
        _ => false,
    };
    if seen.is_some_and(|seen| !seen.is_ok_and(|seen| seen.went() && (place != Place::Storage || seen.body == bytes))) {
        return Err(if place == Place::Storage { "It arrived, but its link doesn’t open. Check the address for the links" } else { "It was sent, but its link doesn’t open" }.into());
    }
    Ok(match place {
        _ if gone => "It works",
        Place::ImgBb => "It works. The test picture goes in a minute",
        Place::Catbox if link.undo.is_empty() => "It works. The test picture goes in an hour",
        _ => "It works. The test picture stays there",
    }.into())
}

impl App {
    fn keys_file(&self) -> PathBuf {
        self.folder.join("places.key")
    }

    /// Whether links can be made at all.
    pub(super) fn linked(&self) -> bool {
        self.prefs.link_to.is_some()
    }

    // ------------------------------------------------------------ setting it up

    /// What's known about the places is only read while their page is open.
    pub(super) fn lay_desk(&mut self) {
        if self.panel.as_ref().is_none_or(|panel| panel.desk.is_some()) {
            return;
        }
        let kept = accounts(&*self.machine, &self.keys_file()).unwrap_or_else(|why| {
            self.say_bad(why);
            Accounts::default()
        });
        let place = self.prefs.link_to.unwrap_or_default();
        if let Some(panel) = &mut self.panel {
            panel.desk = Some(Box::new(Desk { place, now: kept.clone(), kept, testing: false }));
        }
    }

    pub(super) fn desk(&mut self) -> Option<&mut Desk> {
        self.panel.as_mut()?.desk.as_deref_mut()
    }

    /// The keys are only ever on the disk locked by Windows, for this account alone.
    fn keep_accounts(&mut self, all: Accounts) -> Result<(), String> {
        let bytes = serde_json::to_vec(&all).map_err(|e| e.to_string())?;
        snap::disk::write(&self.keys_file(), &self.machine.lock(&bytes)?)?;
        if let Some(desk) = self.desk() {
            desk.kept = all;
        }
        Ok(())
    }

    /// What's to be kept, on top of what's on the disk: it may not have been readable when the page was opened, and then the keys of the
    /// other places aren't on it.
    fn with_the_rest(&mut self, place: Place, wanted: Accounts) -> Result<Accounts, String> {
        // Those that make no sense any more are replaced, but not those that can't be read right now.
        let there = unlocked(&*self.machine, locked(&self.keys_file())?);
        match (there, self.desk()) {
            (Ok(mut all), Some(desk)) if all != desk.kept => {
                all.take(place, wanted);
                desk.now = all.clone();
                Ok(all)
            }
            _ => Ok(wanted),
        }
    }

    /// From now on links are made there.
    pub(super) fn use_place(&mut self) {
        let Some(desk) = self.desk() else { return };
        desk.now.storage.tidy();
        let (place, all) = (desk.place, desk.now.clone());
        if let Some(why) = all.lacks(place) {
            return self.say_bad(why);
        }
        if let Err(why) = self.with_the_rest(place, all).and_then(|all| self.keep_accounts(all)) {
            return self.say_bad(why);
        }
        self.prefs.link_to = Some(place);
        self.prefs.link_days = place.nearest(self.prefs.link_days);
        self.sound(Sound::Done);
        self.say(format!("Links are made with {}", if place == Place::Storage { "your storage" } else if place == Place::Custom { "your address" } else { place.name() }));
    }

    pub(super) fn stop_links(&mut self) {
        self.prefs.link_to = None;
        self.prefs.tasks.retain(|task| *task != Task::Link);
        self.say("No more links");
    }

    /// Everything that was typed in for the place that's looked at.
    pub(super) fn forget_place(&mut self) {
        let Some(desk) = self.desk() else { return };
        let (place, mut all) = (desk.place, desk.kept.clone());
        desk.now.forget(place);
        all.forget(place);
        let file = self.keys_file();
        let old = |()| snap::disk::drop_older(&file).map_err(|_| "Forgotten here, but an old copy of it can’t be deleted right now".to_owned());
        match self.with_the_rest(place, all).and_then(|all| self.keep_accounts(all)).and_then(old) {
            Ok(()) => self.say("Forgotten"),
            Err(why) => self.say_bad(why),
        }
    }

    pub(super) fn test_place(&mut self) {
        let Some(desk) = self.desk() else { return };
        desk.now.storage.tidy();
        let (place, all) = (desk.place, desk.now.clone());
        if let Some(why) = all.lacks(place) {
            return self.say_bad(why);
        }
        desk.testing = true;
        let now = self.now();
        self.aside(move |machine| {
            let tried = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| try_out(machine, &all, place, now)));
            News::Tested(tried.unwrap_or_else(|_| Err("Something went wrong".into())))
        });
    }

    pub(super) fn was_tested(&mut self, how: Result<String, String>) {
        // Nobody's waiting for it any more if the page is closed.
        let Some(desk) = self.desk() else { return };
        desk.testing = false;
        match how {
            Ok(words) => {
                self.sound(Sound::Done);
                self.say(words);
            }
            Err(why) => self.say_bad(why),
        }
    }

    /// Asks for an upload file as ShareX users share them, or takes the one that was dropped on the page.
    pub(super) fn open_place(&mut self, dropped: Option<PathBuf>) {
        self.aside(move |machine| {
            let Some(file) = dropped.or_else(|| machine.pick_file("ShareX upload file", "sxcu")) else { return News::Place(None) };
            let small = std::fs::metadata(&file).is_ok_and(|about| about.len() < 1 << 20);
            let bytes = if small { snap::disk::read(&file).ok().flatten() } else { None };
            News::Place(Some(bytes.ok_or("That isn’t an upload file".to_owned()).and_then(|bytes| Custom::from_file(&bytes))))
        });
    }

    /// It's only filled in. Nothing's kept or sent before somebody has seen where it goes.
    pub(super) fn place_found(&mut self, found: Option<Result<Custom, String>>) {
        match (found, self.desk()) {
            (Some(Ok(custom)), Some(desk)) => {
                let host = custom.host().unwrap_or_default();
                (desk.place, desk.now.custom) = (Place::Custom, custom);
                self.say(format!("It sends pictures to {host}"));
            }
            (Some(Err(why)), Some(_)) => self.say_bad(why),
            _ => {}
        }
    }

    // ------------------------------------------------------------ making one

    pub(super) fn make_link(&mut self, taken: Taken, how: How) {
        let Some(place) = self.prefs.link_to else { return };
        let now = self.now();
        if let Some(link) = self.link_of(&taken).map(str::to_owned) {
            // It's there already.
            return self.copy_link(taken.picture, link);
        }
        if self.sending.iter().any(|(picture, file)| Arc::ptr_eq(picture, &taken.picture) || file.is_some() && *file == taken.saved) {
            return;
        }
        self.sending.push((taken.picture.clone(), taken.saved.clone()));
        let mut part = Arc::default();
        if let Some(card) = self.card_of(&taken.picture) {
            card.linking = true;
            card.sent.store(0, Relaxed);
            part = card.sent.clone();
        } else if self.open && how == How::Asked {
            self.say("Making a link");
        }
        let (prefs, file, ctx) = (self.prefs.clone(), self.keys_file(), self.ctx.clone());
        let days = if place.days().is_empty() { 0 } else { place.nearest(prefs.link_days) };
        let ends = if days > 0 { now + u64::from(days) * 86_400 } else { 0 };
        let sent = Sent { picture: taken.picture.clone(), app: taken.app.clone(), game: taken.game, ends, how, whole: taken.reel.is_none() && !taken.picture.is_empty(),
            copies: if how == How::Asked { self.machine.copies() } else { taken.copies } };
        // Quitting waits a little for it, or nobody would know how to take it away again.
        self.aside_with(self.saving.clone(), move |machine| {
            let made = || {
                let (bytes, ending) = bytes_of(&taken, &prefs, place)?;
                let all = accounts(machine, &file)?;
                let (ask, name) = all.send(place, bytes, ending, Life::Days(days), now)?;
                let answer = machine.send(&ask, &|percent| {
                    if part.swap(percent, Relaxed) != percent {
                        ctx.request_repaint();
                    }
                })?;
                all.answer(place, &ask.url, &name, &answer)
            };
            // Whatever breaks here, somebody's waiting for an answer.
            let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(made)).unwrap_or_else(|_| Err("Something went wrong".into()));
            News::Linked(sent, made)
        });
    }

    /// Only the link, as some programs would rather have the picture if they get both.
    fn copy_link(&mut self, picture: Arc<RgbaImage>, link: String) {
        let quiet = !self.prefs.to_clips;
        self.aside(move |machine| {
            let how = machine.copy_words(&link, quiet).map(|()| "Link copied");
            News::Recopied(picture, machine.copies(), how)
        });
    }

    /// The link of what's on the card, once there is one.
    pub(super) fn link_of(&self, taken: &Taken) -> Option<&str> {
        self.shot_of(taken.saved.as_deref()).or_else(|| self.loose_one(&taken.picture))?.good_link(self.now())
    }

    pub(super) fn was_linked(&mut self, sent: Sent, made: Result<Link, String>) {
        // It may have been saved since that began.
        let at = self.sending.iter().position(|(picture, _)| Arc::ptr_eq(picture, &sent.picture));
        let file = at.and_then(|at| self.sending.swap_remove(at).1);
        // With both there, a place for text gets the link and one for pictures the picture. What was asked for after a shot decides if it
        // goes there by itself.
        let both = sent.whole && !self.prefs.link_first;
        let copies = match sent.how {
            How::Asked => true,
            How::After { copied } => self.prefs.link_first || copied && sent.whole,
        };
        let mut since = vec![sent.copies];
        if let Some(card) = self.card_of(&sent.picture) {
            card.linking = false;
            card.until = None;
            // That picture was copied once more since.
            since.push(card.taken.copies);
        }
        let made = made.and_then(|link| {
            // Written down first: without it nobody could take the picture away again.
            let kept = match self.shots.all.iter_mut().find(|shot| Some(&shot.file) == file.as_ref()) {
                Some(shot) => {
                    (shot.link, shot.undo, shot.ends) = (link.url.clone(), link.undo, sent.ends);
                    self.shots.keep()
                }
                // Only copied, or not in the list any more.
                None => {
                    let (at, (wide, high)) = (self.now(), sent.picture.dimensions());
                    let file = self.shots.no_file("Not saved", at);
                    let shot = Shot { file, at, wide, high, app: sent.app.clone(), link: link.url.clone(), undo: link.undo, ends: sent.ends, gone: true, ..Default::default() };
                    self.loose.retain(|(picture, _)| picture.strong_count() > 0);
                    self.loose.push((Arc::downgrade(&sent.picture), shot.clone()));
                    if shot.can_undo(at) { self.shots.add(shot) } else { Ok(()) }
                }
            };
            if copies {
                let (picture, quiet) = (sent.picture.clone(), !self.prefs.to_clips);
                self.aside_with(self.saving.clone(), move |machine| {
                    let went = machine.copy_link(&link.url, both.then_some(&*picture), quiet, &since);
                    News::Onboard(picture, went.map(|went| went.then_some(if both { "Picture and link copied" } else { "Link copied" })))
                });
            }
            kept
        });
        match made {
            Ok(()) if copies => {}
            Ok(()) => {
                self.sound(Sound::Copy);
                if let Some(card) = self.card_of(&sent.picture) {
                    card.done.push("Link ready");
                } else if self.open {
                    self.say("Link ready");
                }
            }
            Err(why) if self.card.is_some() || self.open => self.say_bad(why),
            // Not over a game, unless it was asked for.
            Err(_) if sent.game && sent.how != How::Asked => {}
            Err(why) => self.tell_wrong(why),
        }
    }

    /// It was to go on the clipboard. None if something else was copied meanwhile, and then that stays there.
    pub(super) fn link_is_ready(&mut self, picture: &Arc<RgbaImage>, how: Result<Option<&'static str>, String>) {
        let copied = match how {
            Ok(copied) => copied,
            Err(why) if self.card.is_some() || self.open => return self.say_bad(why),
            Err(why) => return self.tell_wrong(why),
        };
        self.sound(Sound::Copy);
        if let Some(card) = self.card_of(picture) {
            card.copied(copied);
        } else if self.open {
            self.say(copied.unwrap_or("Link ready"));
        }
    }

    // ------------------------------------------------------------ taking it back

    /// Snap does it itself where the place lets it, or else opens the page for it.
    pub(super) fn take_offline(&mut self, file: &Path) {
        let Some(undo) = self.shot_of(Some(file)).map(|shot| Link { url: shot.link.clone(), undo: shot.undo.clone() }) else { return };
        let ask = match accounts(&*self.machine, &self.keys_file()).and_then(|all| all.undo(&undo, self.now())) {
            Ok(Undo::Ask(ask)) => ask,
            Ok(Undo::Page(url)) => {
                self.machine.browse(&url);
                // It may be gone in a moment, so its link isn't given to anyone any more.
                if let Some(shot) = self.shots.all.iter_mut().find(|shot| shot.file == file) {
                    shot.link.clear();
                }
                let _ = self.shots.keep();
                return self.say("Delete it on the page that opened");
            }
            Err(why) => return self.say_bad(why),
        };
        let file = file.to_owned();
        self.aside(move |machine| {
            let gone = machine.send(&ask, &|_| {}).and_then(|answer| if share::is_gone(&answer) { Ok(()) } else { Err(format!("It’s still online: that place said no ({})", answer.status)) });
            News::Undone(file, gone)
        });
    }

    pub(super) fn was_undone(&mut self, file: &Path, how: Result<(), String>) {
        if let Err(why) = how {
            return self.say_bad(why);
        }
        if let Some(shot) = self.shots.all.iter_mut().find(|shot| shot.file == file) {
            (shot.link, shot.undo, shot.ends) = Default::default();
        }
        self.forget(|shot| shot.gone);
        let _ = self.shots.keep();
        self.sound(Sound::Gone);
        self.say("It’s offline");
    }

    /// One that's only in the list for its link, and isn't wanted there either.
    pub(super) fn forget_link(&mut self, file: &Path) {
        self.shots.all.retain(|shot| shot.file != file);
        match self.shots.keep() {
            Ok(()) => self.say("Forgotten, but its link still works"),
            Err(why) => self.say_bad(why),
        }
    }

    /// What's known of a picture that has a link but no file.
    fn loose_one(&self, picture: &Arc<RgbaImage>) -> Option<&Shot> {
        let (_, shot) = self.loose.iter().find(|(one, _)| std::ptr::eq(one.as_ptr(), Arc::as_ptr(picture)))?;
        // One that could be taken offline may have been, and then it's not in the list any more.
        if shot.undo.is_empty() { Some(shot) } else { self.shot_of(Some(&shot.file)) }
    }

    /// A picture that may have a link already, or gets one right now, has been saved: from here on that belongs to this shot.
    pub(super) fn take_link(&mut self, picture: &Arc<RgbaImage>, to: &mut Shot) {
        if let Some(from) = self.loose_one(picture).cloned() {
            self.shots.all.retain(|shot| shot.file != from.file);
            (to.link, to.undo, to.ends) = (from.link, from.undo, from.ends);
        }
        self.loose.retain(|(one, _)| !std::ptr::eq(one.as_ptr(), Arc::as_ptr(picture)));
        if let Some((_, file)) = self.sending.iter_mut().find(|(one, _)| Arc::ptr_eq(one, picture)) {
            *file = Some(to.file.clone());
        }
    }

    fn shot_of(&self, file: Option<&Path>) -> Option<&Shot> {
        file.and_then(|file| self.shots.all.iter().find(|shot| shot.file == file))
    }

    /// The card, if it's still that shot's.
    pub(super) fn card_of(&mut self, picture: &Arc<RgbaImage>) -> Option<&mut Card> {
        self.card.as_mut().filter(|card| Arc::ptr_eq(&card.taken.picture, picture))
    }

    /// What can happen after a shot. Links are only there once they can be made.
    pub(super) fn tasks(&self) -> impl Iterator<Item = Task> + use<> {
        let linked = self.linked();
        Task::ALL.into_iter().filter(move |task| linked || *task != Task::Link)
    }

    /// Whether the place takes this kind of file. If not, that's only said to somebody who asks for it.
    pub(super) fn takes(&self, file: Option<&Path>) -> bool {
        self.prefs.link_to.is_some_and(|place| file.and_then(ending).is_none_or(|ending| place.most(ending).is_ok()))
    }
}
