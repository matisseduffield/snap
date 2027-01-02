//! The PC as Snap sees it. `win.rs` is the real one; here is one that isn't there, for tests and pictures.

use crate::{
    cut::{About, Dots, Piece, Source},
    film::{Made, Reel, Rolling, Sink, Wanted},
    keys::{Combo, Heard, Job},
    marks::Box2,
    names::When,
    share::web::{Answer, Ask},
};
use image::RgbaImage;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

/// A window that could be shot. The one in front comes first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pane {
    pub area: Box2,
    pub title: String,
    pub app: String,
    /// A part of the window before it, such as its page without the frame around it.
    pub part: bool,
}

/// Everything there was to see at one moment. All places are counted from the top left of the picture.
#[derive(Clone, Default)]
pub struct Grab {
    pub picture: RgbaImage,
    /// Where the picture starts on the desktop.
    pub origin: (i32, i32),
    pub screens: Vec<Box2>,
    pub panes: Vec<Pane>,
    /// Where the window that has the keyboard is.
    pub front: Option<Box2>,
    pub pointer: (i32, i32),
    /// Something fills a whole screen, most likely a game.
    pub game: bool,
}

impl Grab {
    pub fn whole(&self) -> Box2 {
        Box2::new(0, 0, self.picture.width() as i32, self.picture.height() as i32)
    }

    /// The screen with this dot on it.
    pub fn screen(&self, x: i32, y: i32) -> Box2 {
        self.screens.iter().find(|screen| screen.holds(x, y)).or(self.screens.first()).copied().unwrap_or(self.whole())
    }

    /// As much of a window as is in the picture. None if it's on no screen: some programs keep one far away from all of them.
    pub fn seen(&self, pane: Box2) -> Option<Box2> {
        let on_one = self.screens.is_empty() || self.screens.iter().any(|screen| !pane.meet(*screen).is_empty());
        Some(pane.meet(self.whole())).filter(|area| on_one && !area.is_empty())
    }

    /// The smallest thing in the window that's pointed at.
    pub fn pane(&self, x: i32, y: i32) -> Option<&Pane> {
        let front = self.panes.iter().position(|pane| !pane.part && pane.area.holds(x, y))?;
        let parts = self.panes[front + 1..].iter().take_while(|pane| pane.part);
        parts.filter(|pane| pane.area.holds(x, y)).min_by_key(|pane| i64::from(pane.area.wide()) * i64::from(pane.area.high())).or(Some(&self.panes[front]))
    }

    pub fn app_at(&self, area: Box2) -> String {
        let middle = ((area.left + area.right) / 2, (area.top + area.bottom) / 2);
        self.panes.iter().find(|pane| !pane.part && pane.area.holds(middle.0, middle.1)).map(|pane| pane.app.clone()).unwrap_or_default()
    }
}

/// What must never be on a shot, however it got on the screen.
pub const SECRET: [&str; 2] = ["stash", "swap"];

/// Also when the program was renamed a little, as a browser does with one that's downloaded twice: "Stash (1)".
pub fn is_secret(app: &str) -> bool {
    app.split(|c: char| !c.is_alphanumeric()).next().is_some_and(|first| SECRET.iter().any(|one| first.eq_ignore_ascii_case(one)))
}

/// The parts of the picture where such a window can be seen: what's in front of it stays.
pub fn secret_parts(panes: &[Pane]) -> Vec<Box2> {
    let mut found = Vec::new();
    for (at, pane) in panes.iter().enumerate().filter(|(_, pane)| !pane.part && is_secret(&pane.app)) {
        let mut left = vec![pane.area];
        for before in panes[..at].iter().filter(|before| !before.part) {
            left = left.into_iter().flat_map(|piece| piece.without(before.area)).collect();
        }
        found.extend(left);
    }
    found
}

/// How a pin looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PinLook {
    pub edge: bool,
    pub shadow: bool,
    pub solid: u32,
    pub step: u32,
    /// It's there at once, and gone at once.
    pub still: bool,
    /// What's copied from it stays out of Clips.
    pub quiet: bool,
}

/// How big a pin can get: five times its size, but no longer than this on its longest side. A whole screen would take half a gigabyte.
pub fn most_zoom((wide, high): (u32, u32)) -> f32 {
    (10_000.0 / wide.max(high).max(1) as f32).clamp(1.0, 5.0)
}

pub trait Machine: Send + Sync {
    /// Whether nothing of it is real.
    fn pretends(&self) -> bool {
        false
    }
    fn grab(&self, pointer: bool, hide_secrets: bool) -> Result<Grab, String>;
    /// `quiet` keeps it out of what watches the clipboard, such as Clips.
    fn copy_picture(&self, picture: &RgbaImage, quiet: bool) -> Result<(), String>;
    fn copy_words(&self, words: &str, quiet: bool) -> Result<(), String>;
    /// The link, and the picture with it: whoever takes text gets the one, whoever takes pictures the other. Only if the clipboard is
    /// still as it was at one of these counts. False if something else was copied since, which stays.
    fn copy_link(&self, link: &str, picture: Option<&RgbaImage>, quiet: bool, since: &[u32]) -> Result<bool, String>;
    /// Counts every change of the clipboard, whoever makes it.
    fn copies(&self) -> u32;
    /// The file itself, the way Explorer copies one.
    fn copy_file(&self, file: &Path, quiet: bool) -> Result<(), String>;
    /// One line for each line on the picture.
    fn read(&self, picture: &RgbaImage) -> Result<Vec<String>, String>;
    /// `at` is where its corner was on the desktop.
    fn pin(&self, picture: RgbaImage, at: (i32, i32), look: PinLook);
    fn unpin_all(&self);
    /// Whether any pin is on the screen.
    fn has_pins(&self) -> bool;
    /// Its folder, with the file picked out.
    fn show(&self, file: &Path);
    fn open(&self, file: &Path);
    /// A page in the browser.
    fn browse(&self, url: &str);
    /// Sends something to a web address and waits for the answer. Nothing else here goes online. `sent` hears how many percent are gone.
    fn send(&self, ask: &Ask, sent: &dyn Fn(u32)) -> Result<Answer, String>;
    /// So that nobody but this Windows account can read it.
    fn lock(&self, bytes: &[u8]) -> Result<Vec<u8>, String>;
    fn unlock(&self, bytes: &[u8]) -> Result<Vec<u8>, String>;
    fn ask_file(&self, usual: &Path) -> Option<PathBuf>;
    fn ask_folder(&self, now: &Path) -> Option<PathBuf>;
    /// One that's there already, with this ending.
    fn pick_file(&self, says: &str, ending: &str) -> Option<PathBuf>;
    /// To the Recycle Bin.
    fn bin(&self, file: &Path) -> Result<(), String>;
    fn pictures(&self) -> PathBuf;
    fn when(&self) -> When;
    fn local(&self, unix: u64) -> When;
    /// Listens for these from now on instead of what was asked before.
    fn hear(&self, keys: Vec<(Job, Combo)>, before_others: bool, tell: Arc<dyn Fn(Job) + Send + Sync>) -> Vec<(Job, Heard)>;
    /// Waits for the next key that's pressed. None for Escape, or if nobody presses anything.
    fn next_key(&self) -> Option<Combo>;
    /// Whether it starts with Windows.
    fn starts_along(&self) -> bool;
    fn start_along(&self, on: bool) -> Result<(), String>;
    fn move_pointer(&self, x: i32, y: i32);
    /// Where the pointer is on the desktop.
    fn pointer(&self) -> (i32, i32);
    /// Starts recording. What keeps it from starting is said here, and what goes wrong later by the recording itself.
    fn film(&self, wanted: Wanted) -> Result<Box<dyn Rolling>, String>;
    /// Reads a finished recording back. It stays on the thread that opened it.
    fn look_into(&self, file: &Path) -> Result<Box<dyn Source>, String>;
    /// What makes another one like it.
    fn sink(&self, file: &Path, reel: Reel, about: About, quality: u32) -> Result<Box<dyn Sink>, String>;
    /// A thin line around a part of the desktop, in this colour, that's on no picture and in nobody's way. None takes it away.
    fn edge(&self, around: Option<(Box2, [u8; 3])>);
    /// Only the picture of a part of the desktop, without the pointer.
    fn dots(&self, area: Box2, hide_secrets: bool) -> Result<RgbaImage, String>;
    /// Turns the wheel over that dot of the desktop. Down is more than 0.
    fn wheel(&self, at: (i32, i32), notches: i32);
}

#[cfg(windows)]
pub fn find() -> Arc<dyn Machine> {
    if std::env::var_os("SNAP_MADE_UP").is_some() { Arc::new(MadeUp::default()) } else { Arc::new(crate::win::Pc::default()) }
}

#[cfg(target_os = "linux")]
pub fn find() -> Arc<dyn Machine> {
    if std::env::var_os("SNAP_MADE_UP").is_some() || !popup::platform::is_real() { Arc::new(MadeUp::default()) } else { Arc::new(crate::linux::Pc::default()) }
}

/// `SNAP_MADE_UP=1` gives the app its own name for this, so it's never mistaken for the real one.
pub fn known_as() -> &'static str {
    if std::env::var_os("SNAP_MADE_UP").is_some() { "SnapMadeUp" } else { crate::NAME }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Did { Copied(u32, u32), Words(String), Both(u32, u32, String), Hushed, Pinned(u32, u32, (i32, i32)), Unpinned, Showed(PathBuf), Opened(PathBuf), Binned(PathBuf), Heard(usize), Moved(i32, i32), Filmed(Wanted), Paused(bool), Listened(bool, bool), Wheeled(i32), CopiedFile(PathBuf), Edged(Option<Box2>), Browsed(String), Sent(Ask) }

/// A PC that isn't there. What's done to it is only written down.
pub struct MadeUp {
    pub grab: Grab,
    pub did: Arc<Mutex<Vec<Did>>>,
    pub folder: PathBuf,
    pub taken: Vec<Job>,
    pub next: Mutex<Option<Combo>>,
    /// A long page, for scrolling: the area shows this much of it, from here down.
    pub page: Option<(RgbaImage, Mutex<i32>)>,
    pub ways: Ways,
    /// What the web answers.
    pub web: Mutex<Web>,
    /// The file that somebody picks.
    pub picked: Mutex<Option<PathBuf>>,
    /// Whether it starts with Windows.
    pub along: Mutex<bool>,
    /// How often something was copied. Somebody else may too.
    pub copies: std::sync::atomic::AtomicU32,
}

/// Answers what's sent.
pub type Web = Box<dyn Fn(&Ask) -> Result<Answer, String> + Send>;

/// Every place takes it and says so in its own way. Files are given back by the made-up storage.
fn kind_web(ask: &Ask) -> Result<Answer, String> {
    let says = |body: &str| Answer { status: 200, body: body.into(), ..Default::default() };
    Ok(match crate::share::web::address(&ask.url)?.host.as_str() {
        "api.imgbb.com" => says(r#"{"data": {"url": "https://i.example/lighthouse.png", "delete_url": "https://example/lighthouse/away"}}"#),
        "api.imgur.com" => says(r#"{"data": {"link": "https://i.example/lighthouse.png", "deletehash": "a7"}}"#),
        "catbox.moe" | "litterbox.catbox.moe" => says("https://files.catbox.moe/lighthouse.png"),
        _ => says("https://files.example/lighthouse.png"),
    })
}

/// Painted over what's seen of a page: from here down, and this many looks so far.
pub type Over = Box<dyn Fn(&mut RgbaImage, i32, u32) + Send + Sync>;

/// How the long page scrolls.
pub struct Ways {
    /// How far one notch goes.
    pub notch: i32,
    /// How far it glides from one look to the next, until it's there. Nought is at once.
    pub glide: i32,
    /// What doesn't scroll along, such as a header.
    pub over: Option<Over>,
    /// How far it still has to go, and how often it was looked at.
    pub left: Mutex<(i32, u32)>,
}

impl Default for Ways {
    fn default() -> Self {
        Self { notch: 100, glide: 0, over: None, left: Mutex::default() }
    }
}

impl Default for MadeUp {
    fn default() -> Self {
        let picture = RgbaImage::from_fn(1280, 720, |x, y| {
            let page = (160..1120).contains(&x) && (90..610).contains(&y);
            image::Rgba(if page { [250, 250, 252, 255] } else { [(70 + y / 12) as u8, (110 + x / 20) as u8, 150, 255] })
        });
        let pane = |area, title: &str, app: &str, part| Pane { area, title: title.into(), app: app.into(), part };
        let grab = Grab {
            picture,
            screens: vec![Box2::new(0, 0, 1280, 720)],
            panes: vec![
                pane(Box2::new(160, 90, 1120, 610), "Lighthouse Cabin", "Browser", false),
                pane(Box2::new(160, 140, 1120, 610), "", "Browser", true),
                pane(Box2::new(0, 0, 1280, 720), "Notes", "Notes", false),
            ],
            front: Some(Box2::new(160, 90, 1120, 610)),
            pointer: (640, 360),
            ..Default::default()
        };
        static MANY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let many = MANY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Self { grab, did: Arc::default(), folder: std::env::temp_dir().join(format!("snap-made-up-{}-{many}", std::process::id())), taken: Vec::new(), next: Mutex::default(), page: None, ways: Ways::default(), web: Mutex::new(Box::new(kind_web)), picked: Mutex::default(), along: Mutex::default(), copies: 1.into() }
    }
}

impl MadeUp {
    fn did(&self, did: Did) {
        self.did.lock().unwrap().push(did);
    }

    /// Somebody copies something.
    pub fn copy(&self) {
        self.copies.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn take(&self) -> Vec<Did> {
        std::mem::take(&mut self.did.lock().unwrap())
    }
}

const NOW: When = When { year: 2026, month: 12, day: 27, hour: 20, minute: 15, second: 30 };

impl Machine for MadeUp {
    fn pretends(&self) -> bool {
        true
    }
    fn grab(&self, _: bool, _: bool) -> Result<Grab, String> {
        Ok(self.grab.clone())
    }
    fn copy_picture(&self, picture: &RgbaImage, _: bool) -> Result<(), String> {
        self.copy();
        self.did(Did::Copied(picture.width(), picture.height()));
        Ok(())
    }
    fn copy_words(&self, words: &str, quiet: bool) -> Result<(), String> {
        if quiet {
            self.did(Did::Hushed);
        }
        self.copy();
        self.did(Did::Words(words.into()));
        Ok(())
    }
    fn copy_link(&self, link: &str, picture: Option<&RgbaImage>, quiet: bool, since: &[u32]) -> Result<bool, String> {
        if !since.contains(&self.copies()) {
            return Ok(false);
        }
        match picture {
            Some(picture) => {
                self.copy();
                self.did(Did::Both(picture.width(), picture.height(), link.into()));
            }
            None => self.copy_words(link, quiet)?,
        }
        Ok(true)
    }
    fn copies(&self) -> u32 {
        self.copies.load(std::sync::atomic::Ordering::Relaxed)
    }
    fn copy_file(&self, file: &Path, _: bool) -> Result<(), String> {
        self.copy();
        self.did(Did::CopiedFile(file.into()));
        Ok(())
    }
    fn edge(&self, around: Option<(Box2, [u8; 3])>) {
        self.did(Did::Edged(around.map(|(area, _)| area)));
    }
    fn read(&self, _: &RgbaImage) -> Result<Vec<String>, String> {
        Ok(vec!["Left lever first,".into(), "then the door.".into()])
    }
    fn pin(&self, picture: RgbaImage, at: (i32, i32), _: PinLook) {
        self.did(Did::Pinned(picture.width(), picture.height(), at));
    }
    fn unpin_all(&self) {
        self.did(Did::Unpinned);
    }
    fn has_pins(&self) -> bool {
        self.did.lock().unwrap().iter().rev().find(|did| matches!(did, Did::Pinned(..) | Did::Unpinned)).is_some_and(|did| *did != Did::Unpinned)
    }
    fn show(&self, file: &Path) {
        self.did(Did::Showed(file.into()));
    }
    fn open(&self, file: &Path) {
        self.did(Did::Opened(file.into()));
    }
    fn browse(&self, url: &str) {
        self.did(Did::Browsed(url.into()));
    }
    fn send(&self, ask: &Ask, sent: &dyn Fn(u32)) -> Result<Answer, String> {
        self.did(Did::Sent(ask.clone()));
        sent(100);
        self.web.lock().unwrap()(ask)
    }
    fn pick_file(&self, _: &str, _: &str) -> Option<PathBuf> {
        self.picked.lock().unwrap().clone()
    }
    fn lock(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        Ok(bytes.iter().map(|byte| !byte).collect())
    }
    fn unlock(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        self.lock(bytes)
    }
    fn ask_file(&self, usual: &Path) -> Option<PathBuf> {
        Some(usual.with_file_name("asked.png"))
    }
    fn ask_folder(&self, now: &Path) -> Option<PathBuf> {
        Some(now.join("Elsewhere"))
    }
    fn bin(&self, file: &Path) -> Result<(), String> {
        self.did(Did::Binned(file.into()));
        std::fs::remove_file(file).map_err(|e| e.to_string())
    }
    fn pictures(&self) -> PathBuf {
        self.folder.join("Pictures")
    }
    fn when(&self) -> When {
        NOW
    }
    fn local(&self, unix: u64) -> When {
        let day = (unix / 86_400 % 28) as u32 + 1;
        When { day, hour: (unix / 3600 % 24) as u32, minute: (unix / 60 % 60) as u32, ..NOW }
    }
    fn hear(&self, keys: Vec<(Job, Combo)>, _: bool, _: Arc<dyn Fn(Job) + Send + Sync>) -> Vec<(Job, Heard)> {
        self.did(Did::Heard(keys.len()));
        keys.into_iter().map(|(job, _)| (job, if self.taken.contains(&job) { Heard::Taken } else { Heard::Ours })).collect()
    }
    fn next_key(&self) -> Option<Combo> {
        self.next.lock().unwrap().take()
    }
    fn starts_along(&self) -> bool {
        *self.along.lock().unwrap()
    }
    fn start_along(&self, on: bool) -> Result<(), String> {
        *self.along.lock().unwrap() = on;
        Ok(())
    }
    fn move_pointer(&self, x: i32, y: i32) {
        self.did(Did::Moved(x, y));
    }
    fn film(&self, wanted: Wanted) -> Result<Box<dyn Rolling>, String> {
        self.did(Did::Filmed(wanted.clone()));
        let first = image::imageops::crop_imm(&self.grab.picture, wanted.area.left.max(0) as u32, wanted.area.top.max(0) as u32, wanted.area.wide() as u32, wanted.area.high() as u32).to_image();
        Ok(Box::new(MadeUpFilm { wanted, first, did: self.did.clone() }))
    }
    fn look_into(&self, file: &Path) -> Result<Box<dyn Source>, String> {
        let now = std::fs::read(file).map_err(|e| e.to_string())?;
        // What's left of one that was cut is as long as it says.
        let long = String::from_utf8_lossy(&now).strip_prefix("cut ").and_then(|long| long.parse().ok()).unwrap_or(7000);
        Ok(Box::new(MadeUpBack { picture: self.grab.picture.clone(), long: Duration::from_millis(long), at: 0 }))
    }
    fn sink(&self, file: &Path, _: Reel, _: About, _: u32) -> Result<Box<dyn Sink>, String> {
        Ok(Box::new(MadeUpSink(file.into())))
    }
    fn pointer(&self) -> (i32, i32) {
        let moved = self.did.lock().unwrap().iter().rev().find_map(|did| if let Did::Moved(x, y) = did { Some((*x, *y)) } else { None });
        moved.unwrap_or((self.grab.origin.0 + self.grab.pointer.0, self.grab.origin.1 + self.grab.pointer.1))
    }
    fn dots(&self, area: Box2, _: bool) -> Result<RgbaImage, String> {
        let seen = |from: &RgbaImage, down: i32| image::imageops::crop_imm(from, area.left.max(0) as u32, (area.top + down).max(0) as u32, area.wide() as u32, area.high() as u32).to_image();
        let Some((page, down)) = &self.page else { return Ok(seen(&self.grab.picture, 0)) };
        let (mut down, mut left) = (down.lock().unwrap(), self.ways.left.lock().unwrap());
        let now = if self.ways.glide > 0 { left.0.clamp(-self.ways.glide, self.ways.glide) } else { left.0 };
        *down += now;
        *left = (left.0 - now, left.1 + 1);
        let mut picture = seen(page, *down);
        if let Some(over) = &self.ways.over {
            over(&mut picture, *down, left.1);
        }
        Ok(picture)
    }
    fn wheel(&self, _: (i32, i32), notches: i32) {
        self.did(Did::Wheeled(notches));
        if let Some((page, down)) = &self.page {
            let (mut down, mut left) = (down.lock().unwrap(), self.ways.left.lock().unwrap());
            let most = (page.height() as i32 - self.grab.picture.height() as i32).max(0);
            left.0 = (*down + left.0 + notches * self.ways.notch).clamp(0, most) - *down;
            if self.ways.glide == 0 {
                *down += std::mem::take(&mut left.0);
            }
        }
    }
}

/// A recording that isn't one. It's always seven seconds long.
struct MadeUpFilm { wanted: Wanted, first: RgbaImage, did: Arc<Mutex<Vec<Did>>> }

impl Rolling for MadeUpFilm {
    fn pause(&mut self, on: bool) {
        self.did.lock().unwrap().push(Did::Paused(on));
    }
    fn hear(&mut self, sound: bool, mic: bool) {
        self.did.lock().unwrap().push(Did::Listened(sound, mic));
    }
    fn long(&self) -> Duration {
        Duration::from_secs(7)
    }
    fn wrong(&self) -> Option<String> {
        None
    }
    fn stop(self: Box<Self>) -> Result<Made, String> {
        crate::disk::write(&self.wanted.to, b"made up")?;
        Ok(Made { wide: self.first.width(), high: self.first.height(), long: self.long(), bytes: 7, file: self.wanted.to, first: self.first, but: None })
    }
}

/// It goes slowly down what's on the screen, ten frames a second.
struct MadeUpBack { picture: RgbaImage, long: Duration, at: u64 }

impl Source for MadeUpBack {
    fn about(&self) -> About {
        About { wide: self.picture.width() & !1, high: self.picture.height() / 2 & !1, long: self.long, rate: 10, sound: false }
    }
    fn seek(&mut self, to: Duration) -> Result<(), String> {
        self.at = to.as_millis() as u64 / 100;
        Ok(())
    }
    fn next(&mut self) -> Result<Option<Piece>, String> {
        let (about, at) = (self.about(), Duration::from_millis(self.at * 100));
        if at >= self.long {
            return Ok(None);
        }
        self.at += 1;
        let down = (at.as_secs_f32() / 7.0 * about.high as f32) as u32;
        let seen = image::imageops::crop_imm(&self.picture, 0, down.min(self.picture.height() - about.high), about.wide, about.high).to_image();
        Ok(Some(Piece::Frame(Dots::Plain(seen.pixels().flat_map(|dot| [dot.0[2], dot.0[1], dot.0[0], 255]).collect()), at)))
    }
}

struct MadeUpSink(PathBuf);

impl Sink for MadeUpSink {
    fn frame(&mut self, _: &[u8], _: Duration) -> Result<(), String> {
        Ok(())
    }
    fn finish(self: Box<Self>, long: Duration) -> Result<(), String> {
        std::fs::write(&self.0, format!("cut {}", long.as_millis())).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(area: Box2, app: &str) -> Pane {
        Pane { area, app: app.into(), ..Default::default() }
    }

    #[test]
    fn a_password_window_is_hidden_wherever_it_can_be_seen() {
        let panes = [pane(Box2::new(0, 0, 50, 50), "Notes"), pane(Box2::new(20, 20, 100, 100), "Stash"), pane(Box2::new(0, 0, 200, 200), "Browser")];
        let parts = secret_parts(&panes);
        let hidden = |x, y| parts.iter().any(|part| part.holds(x, y));
        assert!(hidden(60, 60) && hidden(30, 90) && !hidden(30, 30) && !hidden(150, 150));
        assert!(secret_parts(&panes[2..]).is_empty());
        for (app, secret) in [("Stash (1)", true), ("swap-0.3.1", true), ("STASH", true), ("Stashed", false), ("My stash", false), ("", false)] {
            assert_eq!(!secret_parts(&[pane(Box2::new(0, 0, 9, 9), app)]).is_empty(), secret, "{app}");
        }
    }

    #[test]
    fn a_big_pin_grows_less_and_keeps_its_shape() {
        assert_eq!([most_zoom((300, 200)), most_zoom((20_000, 100)), most_zoom((0, 0))], [5.0, 1.0, 5.0]);
        assert!((most_zoom((3840, 2160)) * 3840.0 - 10_000.0).abs() < 1.0);
    }

    #[test]
    fn pointing_finds_the_smallest_part_of_the_window_in_front() {
        let grab = MadeUp::default().grab;
        assert_eq!(grab.pane(640, 300).unwrap().area, Box2::new(160, 140, 1120, 610));
        assert_eq!(grab.pane(640, 100).unwrap().area, Box2::new(160, 90, 1120, 610));
        assert_eq!(grab.pane(10, 10).unwrap().app, "Notes");
        assert!(grab.pane(-5, 0).is_none());
    }
}
