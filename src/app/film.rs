//! What goes on for a while: a video, a GIF or a scrolling shot. A small bar beside the area says how long it is, and ends it.

use super::*;
use egui::{CornerRadius, CursorIcon};
use snap::{
    film::{Reel, Wanted},
    scroll::{How, Step},
    shots,
};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

const HIGH: f32 = 48.0;
const KEY: f32 = 34.0;
/// How far the bar stays from the area, and from the edge of the screen when there's no room beside it.
const AWAY: f32 = 14.0;
const INSIDE: f32 = 72.0;
pub const HOT: Color32 = Color32::from_rgb(0xF2, 0x45, 0x3D);
/// What can be chosen of each, one after the other.
pub const RATES: [u32; 4] = [15, 30, 60, 120];
pub const GIF_RATES: [u32; 4] = [10, 15, 20, 30];
pub const WAITS: [u32; 4] = [0, 3, 5, 10];
/// For so many seconds the button that throws it away asks if that's meant.
const SURE: f32 = 3.0;

enum Stage {
    /// It begins at that time of the frames, or is told so by the first of them.
    Waits(Option<f64>),
    Starts,
    Rolls(Box<dyn Rolling>),
    /// The file is being finished.
    Ends,
    /// How high it is so far.
    Scrolls(u32, Arc<AtomicBool>),
}

pub struct Film {
    pub job: Job,
    which: u32,
    /// On the desktop.
    area: Box2,
    screen: Box2,
    app: String,
    game: bool,
    stage: Stage,
    paused: bool,
    /// What was asked for at the start, and what's let through right now: what the PC plays, and the microphone.
    ears: [bool; 2],
    hears: [bool; 2],
    sure: Option<Instant>,
    size: Vec2,
    /// Whether its bar is out of the way for now.
    out: bool,
    frames: u32,
}

impl Film {
    fn colour(&self) -> Color32 {
        match self.stage {
            Stage::Scrolls(..) => BLUE,
            Stage::Rolls(_) if !self.paused => HOT,
            _ => AMBER,
        }
    }
}

/// What was pressed on the bar.
#[derive(Clone, Copy, PartialEq)]
enum Wish { Pause, Ear(usize), Throw, Stop }

impl App {
    /// The area has been chosen, and off it goes.
    pub(super) fn begin_film(&mut self, job: Job, grab: &Grab, area: Box2) {
        let there = |area: Box2| area.moved(grab.origin.0, grab.origin.1);
        self.resume = None;
        self.prefs.last = Some(there(area));
        self.keep_prefs();
        self.window.hide_from_capture(true);
        platform::set_icon(tray_picture(true), format!("Stop {}", if job == Job::Scroll { "scrolling" } else { "recording" }));
        let stage = match self.prefs.film_wait {
            _ if job == Job::Scroll => Stage::Scrolls(0, Arc::default()),
            0 => Stage::Starts,
            _ => Stage::Waits(None),
        };
        let ears = [job == Job::Film && self.prefs.film_sound, job == Job::Film && self.prefs.film_mic];
        self.films += 1;
        let (which, app) = (self.films, grab.app_at(area));
        let screen = there(grab.screen((area.left + area.right) / 2, area.bottom - 1));
        self.film = Some(Film { job, which, area: there(area), screen, app, game: grab.game, stage, paused: false, ears, hears: ears, sure: None, size: Vec2::ZERO, out: false, frames: 0 });
        self.draw_edge();
        motion::settle(self.prefs.still);
        motion::begin(&self.ctx, opening());
        match &self.film {
            Some(Film { stage: Stage::Starts, .. }) => self.roll(),
            Some(Film { stage: Stage::Scrolls(_, stop), .. }) => self.scroll(there(area), stop.clone()),
            _ => {}
        }
        self.film_again();
    }

    /// Whether the key was about what's running: it stops that, and any key stops a page that's scrolling.
    pub(super) fn film_hears(&mut self, job: Job) -> bool {
        let Some(film) = &self.film else { return false };
        let ends = job.takes_time() || film.job == Job::Scroll;
        if ends {
            if self.open && self.panel.is_none() {
                self.put_away();
                self.window.hide();
            }
            self.end_film();
            self.film_again();
        }
        ends
    }

    /// Its bar comes back once nothing else is open.
    pub(super) fn film_again(&mut self) {
        if let Some(film) = &mut self.film {
            (film.frames, film.size) = (0, Vec2::ZERO);
            self.ctx.request_repaint();
        }
    }

    /// Something on the side broke. If it was this, there's nothing left to wait for.
    pub(super) fn film_broke(&mut self) {
        if self.film.as_ref().is_some_and(|film| matches!(film.stage, Stage::Starts | Stage::Ends | Stage::Scrolls(..))) {
            self.film_is_over();
        }
    }

    fn draw_edge(&self) {
        let [r, g, b, _] = self.film.as_ref().map_or(HOT, Film::colour).to_array();
        self.machine.edge(self.film.as_ref().map(|film| (film.area, [r, g, b])));
    }

    /// Where the next one goes. It's always a file, whatever else happens with it.
    fn film_file(&self, job: Job, app: &str) -> PathBuf {
        let (prefs, when) = (&self.prefs, self.machine.when());
        let folder = names::folder(&self.shots_folder(), prefs.sub, when, app);
        let name = names::name(prefs.naming, when, app, prefs.number, self.now() ^ 0x9E37_79B9_7F4A_7C15);
        names::free(&folder, &name, if job == Job::Gif { Reel::Gif } else { Reel::Video }.ending(), |path| path.exists())
    }

    fn roll(&mut self) {
        let Some(film) = &self.film else { return };
        let which = film.which;
        let (prefs, gif) = (&self.prefs, film.job == Job::Gif);
        let wanted = Wanted {
            reel: if gif { Reel::Gif } else { Reel::Video },
            area: film.area,
            rate: if gif { prefs.gif_rate } else { prefs.film_rate },
            scale: if gif { prefs.gif_scale } else { prefs.film_scale },
            quality: if gif { prefs.gif_quality } else { prefs.film_quality },
            pointer: prefs.film_pointer,
            clicks: prefs.film_clicks,
            sound: film.ears[0],
            mic: film.ears[1],
            hide_secrets: prefs.hide_secrets,
            wait: Duration::from_millis(GONE),
            to: self.film_file(film.job, &film.app),
        };
        if prefs.naming == names::Naming::Number {
            self.prefs.number = self.prefs.number.wrapping_add(1).max(1);
            self.keep_prefs();
        }
        self.aside(move |machine| News::Rolls(which, machine.film(wanted)));
    }

    pub(super) fn rolls(&mut self, which: u32, began: Result<Box<dyn Rolling>, String>) {
        match (&mut self.film, began) {
            (Some(film), Ok(rolling)) if film.which == which && matches!(film.stage, Stage::Starts) => {
                film.stage = Stage::Rolls(rolling);
                self.draw_edge();
                self.ctx.request_repaint();
            }
            // Nobody wants it any more. Throwing it away takes a moment.
            (_, Ok(rolling)) => _ = std::thread::spawn(move || drop(rolling)),
            (film, Err(why)) => {
                if film.as_ref().is_none_or(|film| film.which != which) {
                    return;
                }
                self.film_is_over();
                self.tell_wrong(why);
            }
        }
    }

    fn scroll(&self, area: Box2, stop: Arc<AtomicBool>) {
        let how = How { to_top: self.prefs.scroll_top, most: self.prefs.scroll_most, hide_secrets: self.prefs.hide_secrets, ..Default::default() };
        let (tell, ctx) = (self.tell.clone(), self.ctx.clone());
        self.aside_with(self.saving.clone(), move |machine| {
            std::thread::sleep(if machine.pretends() { Duration::ZERO } else { Duration::from_millis(GONE) });
            let mut go_on = |step: Step| {
                let _ = tell.send(News::Scrolled(step.high));
                ctx.request_repaint();
                !stop.load(Relaxed)
            };
            News::Tall(snap::scroll::take(machine, area, &how, &mut go_on))
        });
    }

    pub(super) fn scrolled(&mut self, high: u32) {
        if let Some(Film { stage: Stage::Scrolls(now, _), .. }) = &mut self.film {
            *now = high;
        }
    }

    pub(super) fn tall(&mut self, long: Result<snap::scroll::Long, String>) {
        let Some(film) = self.film.take() else { return };
        self.film_is_over();
        match long {
            Ok(long) => self.was_cut(Job::Scroll, Taken { picture: Arc::new(long.picture), at: (film.area.left, film.area.top), app: film.app, note: long.but, ..Default::default() }),
            Err(why) => self.tell_wrong(why),
        }
    }

    /// Nothing's on the screen of it any more.
    fn film_is_over(&mut self) {
        self.film = None;
        self.machine.edge(None);
        platform::set_icon(tray_picture(false), NAME.into());
        if !self.open && self.panel.is_none() && self.cover.is_none() {
            self.window.hide();
        }
        self.window.hide_from_capture(false);
    }

    /// Ends it and keeps what there is. One that hasn't begun is just gone.
    pub(crate) fn end_film(&mut self) {
        let Some(film) = &mut self.film else { return };
        match std::mem::replace(&mut film.stage, Stage::Ends) {
            Stage::Rolls(rolling) => {
                self.draw_edge();
                self.aside_with(self.saving.clone(), move |machine| News::Filmed(keep(machine, rolling)));
                self.ctx.request_repaint();
            }
            Stage::Scrolls(high, stop) => {
                stop.store(true, Relaxed);
                film.stage = Stage::Scrolls(high, stop);
            }
            Stage::Waits(_) | Stage::Starts => {
                self.film_is_over();
                self.next_card();
            }
            Stage::Ends => {}
        }
    }

    pub(super) fn filmed(&mut self, made: Result<Made, String>) {
        let film = self.film.take();
        self.film_is_over();
        let game = film.as_ref().is_some_and(|film| film.game) && !self.prefs.card_in_games;
        let made = match made {
            Ok(made) => made,
            Err(why) => return self.tell_wrong(why),
        };
        self.keep_film(made, film.map(|film| film.app).unwrap_or_default(), game, None);
    }

    /// It goes where it was asked to go. `again` is one that was cut, and whether the whole one was on the clipboard.
    pub(super) fn keep_film(&mut self, made: Made, app: String, game: bool, again: Option<bool>) {
        if again.is_some() {
            self.sound(Sound::Done);
        } else if self.prefs.shutter {
            self.shutter();
        } else {
            self.sound(Sound::Done);
        }
        let long = (made.long.as_secs_f32().round() as u32).max(1);
        let still = self.keep_still(&made);
        let mut wrong = self.shots.add(Shot { file: made.file.clone(), at: self.now(), wide: made.wide, high: made.high, app: app.clone(), long, still, ..Default::default() }).err();
        let (prefs, file) = (self.prefs.clone(), made.file.clone());
        let mut copied = false;
        if prefs.does(Task::Copy) || again == Some(true) {
            match self.machine.copy_file(&file, !prefs.to_clips) {
                Ok(()) => copied = true,
                Err(why) => wrong = wrong.or(Some(why)),
            }
        } else if prefs.does(Task::Path)
            && let Err(why) = self.machine.copy_words(&file.to_string_lossy(), !prefs.to_clips)
        {
            wrong = wrong.or(Some(why));
        }
        if prefs.does(Task::Show) && again.is_none() {
            self.machine.show(&file);
        }
        let taken = Taken { picture: Arc::new(made.first), app, saved: Some(file), reel: Some((long, made.bytes)), game, copies: self.machine.copies(), ..Default::default() };
        let sent = (prefs.does(Task::Link) && self.takes(taken.saved.as_deref())).then(|| taken.clone());
        if (again.is_some() || prefs.does(Task::Card) && !game || prefs.asks() || made.but.is_some() || wrong.is_some()) && !self.open {
            self.lay_card(Card::of(&self.ctx, taken, copied, None, false));
        } else if self.open {
            self.say("Saved");
        }
        if let Some(why) = wrong {
            self.say_bad(why);
        } else if let Some(but) = made.but {
            self.say(but);
        }
        if let Some(taken) = sent {
            self.make_link(taken, super::How::After { copied });
        }
    }

    /// A small picture of it, as a file, as that can't be had from a video later.
    fn keep_still(&self, made: &Made) -> Option<PathBuf> {
        let part = (440.0 / made.first.width() as f32).max(280.0 / made.first.height() as f32).min(1.0);
        let less = |many: u32| ((many as f32 * part) as u32).clamp(1, 2048);
        let small = image::imageops::thumbnail(&made.first, less(made.first.width()), less(made.first.height()));
        let name = made.file.file_name()?.to_string_lossy().into_owned();
        let file = names::free(&self.folder.join("stills"), &name, "png", |path| path.exists());
        snap::disk::write(&file, &encode(&small, Format::Png, 100).ok()?).ok()?;
        Some(file)
    }

    /// Before the app stops: what's running is kept.
    pub(super) fn finish_film(&mut self) {
        if let Some(Film { stage: Stage::Rolls(_) | Stage::Scrolls(..), .. }) = &self.film {
            self.end_film();
        }
    }

    // ------------------------------------------------------------ the bar beside it

    /// What it says, and how wide all of it is.
    fn film_words(&self, film: &Film, time: f64) -> String {
        match &film.stage {
            Stage::Waits(until) => format!("{}", until.map_or(self.prefs.film_wait, |until| (until - time).ceil().max(1.0) as u32)),
            Stage::Starts => "0:00".into(),
            Stage::Rolls(rolling) => shots::time(rolling.long().as_secs()),
            Stage::Ends => "Saving".into(),
            Stage::Scrolls(0, _) => "Starting".into(),
            Stage::Scrolls(high, _) => format!("{high} high"),
        }
    }

    fn film_keys(film: &Film) -> Vec<(Wish, Icon, &'static str)> {
        let mut keys = Vec::new();
        if matches!(film.stage, Stage::Rolls(_)) {
            keys.push(if film.paused { (Wish::Pause, Icon::Play, "Go on") } else { (Wish::Pause, Icon::Pause, "Pause") });
            if film.ears[0] {
                keys.push(if film.hears[0] { (Wish::Ear(0), Icon::Speaker, "Leave the PC’s sound out") } else { (Wish::Ear(0), Icon::SpeakerOff, "Record the PC’s sound") });
            }
            if film.ears[1] {
                keys.push(if film.hears[1] { (Wish::Ear(1), Icon::Mic, "Mute the microphone") } else { (Wish::Ear(1), Icon::MicOff, "Unmute the microphone") });
            }
            keys.push((Wish::Throw, Icon::Trash, "Throw it away"));
        }
        keys
    }

    /// Without the room for its shadow.
    fn film_size(&self, film: &Film, time: f64) -> Vec2 {
        let words = self.film_words(film, time);
        // As wide as it's going to be, so that it doesn't twitch with every second.
        let steady = match film.stage {
            Stage::Rolls(_) if words.len() <= 5 => "00:00".into(),
            Stage::Scrolls(..) => "00000 high".into(),
            _ => words.replace(|c: char| c.is_ascii_digit(), "0"),
        };
        let wide = self.ctx.fonts_mut(|fonts| fonts.layout_no_wrap(steady, bold(15.0), TEXT).size().x.ceil());
        let stop = if matches!(film.stage, Stage::Ends) { 0.0 } else { STOP + 12.0 };
        vec2(18.0 + 10.0 + 11.0 + wide + 12.0 + Self::film_keys(film).len() as f32 * (KEY + 2.0) + stop + 7.0, HIGH)
    }

    /// Below the area, above it, or inside where there's no room: it's on no picture either way.
    fn film_place(film: &Film, size: Vec2, scale: f32) -> (i32, i32) {
        let (wide, high, away) = (size.x * scale, size.y * scale, AWAY * scale);
        let (area, screen) = (film.area.rect(), film.screen.rect());
        let x = (area.center().x - wide / 2.0).clamp(screen.left() + away, (screen.right() - wide - away).max(screen.left() + away));
        let y = match () {
            () if area.bottom() + away + high + away <= screen.bottom() => area.bottom() + away,
            () if area.top() - away - high >= screen.top() => area.top() - away - high,
            () => area.bottom().min(screen.bottom()) - INSIDE * scale - high,
        };
        (x.round() as i32, y.round() as i32)
    }

    /// All of its window.
    #[cfg(test)]
    pub(super) fn film_room(&self) -> Vec2 {
        let time = self.ctx.input(|i| i.time);
        self.film.as_ref().map_or(Vec2::ZERO, |film| self.film_size(film, time)) + Vec2::splat(2.0 * ROOM)
    }

    /// What it does by itself, whatever is drawn meanwhile.
    pub(super) fn watch_film(&mut self, ctx: &egui::Context) {
        let (time, wait, most) = (ctx.input(|i| i.time), self.prefs.film_wait, u64::from(self.prefs.film_most) * 60);
        let Some(film) = &mut self.film else { return };
        match &mut film.stage {
            Stage::Waits(until) => {
                let left = *until.get_or_insert(time + f64::from(wait)) - time;
                if left <= 0.0 {
                    film.stage = Stage::Starts;
                    return self.roll();
                }
                ctx.request_repaint_after(Duration::from_secs_f64(left.fract().max(0.016)));
            }
            Stage::Rolls(rolling) => {
                let long = rolling.long();
                if rolling.wrong().is_some() || most > 0 && long.as_secs() >= most {
                    return self.end_film();
                }
                // The next second.
                ctx.request_repaint_after(Duration::from_secs(1).saturating_sub(Duration::from_nanos(long.subsec_nanos().into())).max(Duration::from_millis(16)));
            }
            _ => {}
        }
    }

    pub(super) fn draw_film(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let time = ctx.input(|i| i.time);
        let Some(mut film) = self.film.take() else { return };
        let size = self.film_size(&film, time);
        let scale = ctx.pixels_per_point();
        let whole = size + Vec2::splat(2.0 * ROOM);
        let pixels = (whole * scale).round();
        let (x, y) = Self::film_place(&film, size, scale);
        let room = (ROOM * scale).round() as i32;
        // Nothing keeps a window out of a recording on Linux, so the bar goes while it would be on it. The icon and the key end it too.
        let bar = Box2::new(x, y, x + (size.x * scale) as i32, y + (size.y * scale) as i32);
        let out = popup::here("", "out") == "out" && matches!(film.stage, Stage::Starts | Stage::Rolls(_)) && !bar.meet(film.area).is_empty();
        let (x, y) = if out { (-9_000, -9_000) } else { (x, y) };
        let again = size != film.size || out != film.out;
        (film.size, film.out) = (size, out);
        self.window.rest_at((x - room, y - room), (pixels.x as i32, pixels.y as i32), again);
        film.frames += 1;
        match film.frames {
            ..3 => ctx.request_repaint(),
            3 => self.window.uncover(),
            _ => {}
        }
        let open = motion::run(&ctx, opening(), motion::SMOOTH).map_or(1.0, |gone| motion::ease(gone / motion::SMOOTH));
        let mut wish = None;
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            ui.multiply_opacity(open);
            let bar = Rect::from_min_size(Pos2::ZERO, whole).shrink(ROOM).translate(vec2(0.0, motion::near(ui.ctx(), 8.0 * (1.0 - open))));
            wish = self.film_bar(ui, &mut film, bar, time);
        });
        let act = match (wish, &mut film.stage) {
            (Some(Wish::Pause), Stage::Rolls(rolling)) => {
                film.paused = !film.paused;
                rolling.pause(film.paused);
                true
            }
            (Some(Wish::Ear(which)), Stage::Rolls(rolling)) => {
                film.hears[which] = !film.hears[which];
                rolling.hear(film.hears[0], film.hears[1]);
                false
            }
            _ => false,
        };
        let throw = wish == Some(Wish::Throw);
        let sure = film.sure.is_some();
        if throw && !sure {
            film.sure = Some(Instant::now());
        }
        self.film = Some(film);
        if act {
            self.draw_edge();
        }
        if throw && sure {
            // Its file goes on the side, as that takes a moment.
            let film = self.film.take();
            std::thread::spawn(move || drop(film));
            self.film_is_over();
            self.sound(Sound::Gone);
            self.next_card();
        } else if wish == Some(Wish::Stop) {
            self.end_film();
        }
    }

    fn film_bar(&self, ui: &egui::Ui, film: &mut Film, bar: Rect, time: f64) -> Option<Wish> {
        let (ctx, painter) = (ui.ctx(), ui.painter());
        painter.add(look::SHADOW.as_shape(bar, round(HIGH / 2.0)));
        painter.rect(bar, round(HIGH / 2.0), look::PANEL, Stroke::new(1.0, white(28)), egui::StrokeKind::Inside);
        // It can be moved out of the way.
        let grip = ui.interact(bar, Id::unique("film bar"), Sense::drag());
        if grip.drag_started_by(PointerButton::Primary) {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let mut left = bar.left() + 18.0;
        let y = bar.center().y;
        let dot = pos2(left + 5.0, y);
        painter.circle_filled(dot, 9.0, film.colour().gamma_multiply(0.22));
        painter.circle_filled(dot, 5.0, film.colour());
        left += 10.0 + 11.0;
        let words = self.film_words(film, time);
        write(painter, pos2(left, y), &words, bold(15.0), 200.0, TEXT);
        let keys = Self::film_keys(film);
        let stop = Rect::from_min_size(pos2(bar.right() - 7.0 - STOP, y - KEY / 2.0), vec2(STOP, KEY));
        let ends = matches!(film.stage, Stage::Ends);
        left = if ends { bar.right() } else { stop.left() - 5.0 } - keys.len() as f32 * (KEY + 2.0);
        let mut wish = None;
        if film.sure.is_some_and(|since| since.elapsed().as_secs_f32() > SURE) {
            film.sure = None;
        }
        for (which, icon, says) in keys {
            let rect = Rect::from_min_size(pos2(left, y - KEY / 2.0), Vec2::splat(KEY));
            left += KEY + 2.0;
            let asks = which == Wish::Throw && film.sure.is_some();
            let answer = press(ui, rect, Id::unique(("film key", says)), if asks { "Press again to throw it away" } else { says });
            let lit = near(ctx, &answer);
            painter.circle_filled(rect.center(), KEY / 2.0, if asks { HOT } else { white((26.0 * lit) as u8) });
            focused(painter, rect, KEY / 2.0, &answer);
            draw(painter, rect.center(), icon, 17.0, 1.6, if asks { Color32::WHITE } else { QUIET.lerp_to_gamma(TEXT, 0.6 + 0.4 * lit) });
            if asks {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
            if answer.clicked() {
                wish = Some(which);
            }
        }
        if !ends {
            let answer = press(ui, stop, Id::unique("film stop"), "Stop");
            let lit = near(ctx, &answer);
            let begun = !matches!(film.stage, Stage::Waits(_) | Stage::Starts);
            let back = if matches!(film.stage, Stage::Scrolls(..)) { BLUE } else if begun { HOT } else { RAISED };
            painter.rect_filled(stop, round(KEY / 2.0), back.lerp_to_gamma(Color32::WHITE, 0.12 * lit));
            focused(painter, stop, KEY / 2.0, &answer);
            if begun {
                painter.rect_filled(Rect::from_center_size(pos2(stop.left() + 18.0, y), Vec2::splat(11.0)), round(2.5), Color32::WHITE);
                write(painter, pos2(stop.left() + 31.0, y), "Stop", bold(14.0), 50.0, Color32::WHITE);
            } else {
                write_mid(painter, stop.center(), "Cancel", bold(14.0), STOP, TEXT);
            }
            if answer.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            if answer.clicked() {
                wish = Some(Wish::Stop);
            }
        }
        wish
    }
}

/// How wide the button at the end is.
const STOP: f32 = 78.0;

/// Finishes the file. What's left of it when that fails is for whoever looks in the folder.
fn keep(_: &dyn Machine, rolling: Box<dyn Rolling>) -> Result<Made, String> {
    let wrong = rolling.wrong();
    let mut made = rolling.stop()?;
    // Why it stopped by itself matters more than what else there is to say.
    made.but = wrong.or(made.but);
    Ok(made)
}

impl App {
    // ------------------------------------------------------------ what's wanted with one that's there

    pub(super) fn grant_film(&mut self, wish: card::Wish, file: &Path) {
        use card::Wish;
        match wish {
            Wish::Play => self.machine.open(file),
            Wish::Bin => self.throw(file),
            Wish::Save => self.machine.show(file),
            _ => match self.machine.copy_file(file, !self.prefs.to_clips) {
                Ok(()) => {
                    self.sound(Sound::Copy);
                    self.say("Copied");
                }
                Err(why) => self.say_bad(why),
            },
        }
    }

    /// A saved shot or recording goes to the Recycle Bin.
    pub(super) fn throw(&mut self, file: &Path) {
        match self.machine.bin(file) {
            Ok(()) => {
                let now = self.now();
                let online = self.shots.all.iter().any(|shot| shot.file == file && shot.is_online(now));
                self.forget(|shot| shot.file == file);
                let _ = self.shots.keep();
                self.sound(Sound::Gone);
                self.say(if online { popup::here("In the Recycle Bin, but its link still works", "In the trash, but its link still works") } else { popup::here("In the Recycle Bin", "In the trash") });
            }
            Err(why) => self.say_bad(why),
        }
    }

    /// Takes them off the list, with the small pictures of recordings, which are only for that. Gives back how many stay for their link.
    pub(super) fn forget(&mut self, which: impl Fn(&Shot) -> bool) -> usize {
        for still in self.shots.all.iter().filter(|shot| which(shot)).filter_map(|shot| shot.still.as_ref()) {
            let _ = std::fs::remove_file(still);
        }
        self.shots.forget(which, self.now())
    }

    // ------------------------------------------------------------ in the settings

    /// What it looks like while it's recording, with these settings.
    pub(super) fn little_film(&self, ui: &egui::Ui, rect: Rect) {
        let (ctx, prefs) = (ui.ctx(), &self.prefs);
        let shown = |name: &'static str, on: bool| motion::turn(ctx, Id::unique(("little film", name)), on, motion::QUICK);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        coloured(&painter, rect, 13.0, RED);
        let area = Rect::from_min_size(pos2((rect.center().x - 150.0).round(), rect.top() + 18.0), vec2(300.0, 86.0));
        painter.rect_filled(area, 0.0, Color32::from_rgb(0xEC, 0xEE, 0xF1));
        for (at, wide) in [96.0, 70.0, 84.0].into_iter().enumerate() {
            painter.rect_filled(Rect::from_min_size(area.min + vec2(16.0, 20.0 + at as f32 * 18.0), vec2(wide, 7.0)), round(3.0), Color32::from_rgb(0xC3, 0xC9, 0xD0));
        }
        for (at, colour) in [SKY, TEAL, ORANGE].into_iter().enumerate() {
            painter.rect_filled(Rect::from_min_size(area.min + vec2(136.0 + at as f32 * 50.0, 18.0), vec2(42.0, 50.0)), round(6.0), colour);
        }
        painter.rect_stroke(area, 0.0, Stroke::new(2.0, HOT), egui::StrokeKind::Outside);
        let at = area.min + vec2(222.0, 52.0);
        let there = shown("pointer", prefs.film_pointer);
        let ring = shown("ring", prefs.film_clicks) * there;
        if ring > 0.0 {
            painter.circle(at - vec2(5.0, 5.0), 13.0 * (0.7 + 0.3 * ring), AMBER.gamma_multiply(0.35 * ring), Stroke::new(2.0, AMBER.gamma_multiply(ring)));
        }
        if there > 0.0 {
            draw(&painter, at, Icon::Pointer, 17.0, 4.0, Color32::BLACK.gamma_multiply(there));
            draw(&painter, at, Icon::Pointer, 17.0, 1.8, Color32::WHITE.gamma_multiply(there));
        }
        // The bar below it, half as big. It grows with what's recorded.
        let ears = [shown("sound", prefs.film_sound), shown("mic", prefs.film_mic)];
        let wide = 156.0 + 24.0 * (ears[0] + ears[1]);
        let bar = Rect::from_center_size(pos2(rect.center().x, area.bottom() + 33.0), vec2(wide, 34.0));
        painter.add(look::SHADOW.as_shape(bar, round(17.0)));
        painter.rect(bar, round(17.0), look::PANEL, Stroke::new(1.0, white(28)), egui::StrokeKind::Inside);
        painter.circle_filled(bar.left_center() + vec2(17.0, 0.0), 4.0, HOT);
        write(&painter, bar.left_center() + vec2(28.0, 0.0), "0:12", bold(12.5), 40.0, TEXT);
        let mut left = bar.left() + 72.0;
        for (icon, there) in [(Icon::Pause, 1.0), (Icon::Speaker, ears[0]), (Icon::Mic, ears[1])] {
            if there > 0.0 {
                draw(&painter, pos2(left, bar.center().y), icon, 13.0, 1.6, TEXT.gamma_multiply(0.8 * there));
            }
            left += 24.0 * there;
        }
        let stop = Rect::from_min_max(pos2(bar.right() - 62.0, bar.top() + 5.0), pos2(bar.right() - 5.0, bar.bottom() - 5.0));
        painter.rect_filled(stop, CornerRadius::same(12), HOT);
        painter.rect_filled(Rect::from_center_size(stop.left_center() + vec2(13.0, 0.0), Vec2::splat(8.0)), round(2.0), Color32::WHITE);
        write(&painter, stop.left_center() + vec2(22.0, 0.0), "Stop", bold(11.5), 34.0, Color32::WHITE);
    }
}
