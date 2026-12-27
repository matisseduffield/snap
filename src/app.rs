//! The popup, the window, the capture screen and the card: what they know, and what happens when something is pressed. How they look is
//! in the files below. All of them are the same window, as only one is ever there.

use eframe::egui::{self, Color32, Id, Key, Painter, PointerButton, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2, pos2, vec2};
use image::RgbaImage;
use popup::{
    look::{self, BLUE, QUIET, ROOM, TEXT, WIDTH, bold, medium, white},
    motion, paint,
    platform::{self, Event, Window},
    sound::Sound,
};
use snap::{
    NAME, bake,
    icons::Icon,
    keys::{Combo, Heard, Job},
    machine::{self, Grab, Machine, PinLook},
    marks::{Box2, Cut, Mark},
    names,
    prefs::{Format, Prefs, Task},
    shots::{Shot, Shots},
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

mod card;
mod cover;
mod parts;
#[cfg(test)]
mod pictures;
mod popup_page;
mod settings;
#[cfg(test)]
mod tests;
mod window;

use card::Card;
use cover::Cover;
use popup_page::square;
use parts::*;

const MARGIN: f32 = 8.0;
pub const WINDOW: Vec2 = vec2(860.0, 580.0);
/// How long the popup takes to be gone from the screen before that's shot.
const GONE: u64 = 180;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page { Main, Menu }

/// A finished picture and where it came from.
#[derive(Clone)]
pub struct Taken {
    pub picture: Arc<RgbaImage>,
    /// Where its corner was on the desktop.
    pub at: (i32, i32),
    pub app: String,
    pub saved: Option<PathBuf>,
    /// Something else is filling the screen, most likely a game.
    pub game: bool,
}

/// What became of a shot.
#[derive(Default)]
struct Done {
    copied: bool,
    shot: Option<Shot>,
    words: Option<String>,
    wrong: Option<String>,
}

/// What other threads found out.
enum News {
    Key(Job),
    Grabbed(Job, Result<Grab, String>),
    /// Cut out, and still to be dealt with.
    Cut(Job, Taken),
    /// Drawn on, and still to be dealt with.
    Drawn(Taken),
    Carried(Taken, Done, bool),
    Read(Result<String, String>),
    /// What's written on a shot that was saved.
    Found(PathBuf, String),
    Thumb(PathBuf, Option<RgbaImage>),
    /// A shot from the list, whole again, and what's wanted with it.
    Loaded(PathBuf, card::Wish, Option<RgbaImage>),
    Pressed(Job, usize, Option<Combo>),
    Folder(Option<PathBuf>),
    Said(Result<&'static str, String>),
}

struct Toast { words: String, bad: bool, since: Instant }

pub struct App {
    ctx: egui::Context,
    window: Window,
    folder: PathBuf,
    machine: Arc<dyn Machine>,
    events: mpsc::Receiver<Event>,
    tell: mpsc::Sender<News>,
    news: mpsc::Receiver<News>,
    prefs: Prefs,
    shots: Shots,
    thumbs: HashMap<PathBuf, Option<TextureHandle>>,
    heard: HashMap<Combo, Heard>,
    /// The next key that's pressed is for this.
    asking: Option<(Job, usize)>,
    /// The shot that's on its way is of a window that's still to be pointed at.
    picking: bool,

    page: Page,
    /// The page that was drawn last, to see it turn.
    drawn: Page,
    entering: Option<f32>,
    panel: Option<window::Panel>,
    cover: Option<Box<Cover>>,
    card: Option<Card>,
    /// A shot is on its way, and another key press waits for it.
    busy: Option<Instant>,
    /// The window was open before the shot, and comes back after it.
    resume: Option<window::Panel>,
    toast: Option<Toast>,
    along: bool,

    unseen: bool,
    hushed: bool,
    open: bool,
    opened: Instant,
    had_focus: bool,
    /// The popup has closed, and is still fading.
    leaving: bool,
    size: Vec2,
    /// For tests and pictures: the time it is.
    frozen: Option<u64>,
    #[cfg(test)]
    sounded: std::cell::RefCell<Vec<Sound>>,
}

/// The app's own picture, for the bar.
fn tray_picture() -> platform::Picture {
    let size = platform::icon_size();
    let ctx = egui::Context::default();
    let mut picture = RgbaImage::new(size as u32, size as u32);
    let room = Rect::from_min_size(Pos2::ZERO, Vec2::splat(size as f32));
    let out = ctx.clone().run_ui(egui::RawInput { screen_rect: Some(room), ..Default::default() }, |ui| {
        // Without its tile, and a little bigger.
        frame_and_sun(&ui.ctx().layer_painter(egui::LayerId::background()), room.expand(size as f32 * 0.16));
    });
    let mut paper = bake::Paper::default();
    paper.take(out.textures_delta, out.shapes);
    paper.over(&ctx, &mut picture, 1.0);
    // What was drawn has its colours already dimmed by how solid they are.
    for dot in picture.pixels_mut() {
        let solid = u16::from(dot[3]).max(1);
        (0..3).for_each(|c| dot[c] = (u16::from(dot[c]) * 255 / solid).min(255) as u8);
    }
    platform::Picture { size, dots: picture.into_raw() }
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, quietly: bool) -> Self {
        look::style(&cc.egui_ctx);
        let window = Window::of(cc);
        let (tell, events) = mpsc::channel();
        let mut app = Self::with(cc.egui_ctx.clone(), window, std::env::var_os("SNAP_DIR").map_or_else(platform::data_folder, PathBuf::from), machine::find(), events);
        platform::set_anchor(app.prefs.anchor);
        platform::set_icon(tray_picture(), NAME.into());
        let waker = cc.egui_ctx.clone();
        platform::start_shell(window, move |event| {
            let _ = tell.send(event);
            waker.request_repaint();
        });
        app.hear();
        if quietly {
            app.hushed = true;
            window.hide_once_drawn();
        } else {
            motion::settle(app.prefs.still);
            (app.unseen, app.open) = (false, true);
            // Windows may have given the focus to nobody.
            platform::watch();
            app.look_after_shots();
            motion::begin(&cc.egui_ctx, opening());
        }
        app
    }

    fn with(ctx: egui::Context, window: Window, folder: PathBuf, machine: Arc<dyn Machine>, events: mpsc::Receiver<Event>) -> Self {
        let (tell, news) = mpsc::channel();
        Self {
            ctx,
            window,
            prefs: Prefs::load(&folder.join("settings.json")),
            shots: Shots::load(folder.join("shots.json")),
            folder,
            machine,
            events,
            tell,
            news,
            thumbs: HashMap::new(),
            heard: HashMap::new(),
            asking: None,
            picking: false,
            page: Page::Main,
            drawn: Page::Main,
            entering: None,
            panel: None,
            cover: None,
            card: None,
            busy: None,
            resume: None,
            toast: None,
            along: false,
            unseen: true,
            hushed: false,
            open: false,
            opened: Instant::now(),
            had_focus: false,
            leaving: false,
            size: Vec2::ZERO,
            frozen: None,
            #[cfg(test)]
            sounded: Default::default(),
        }
    }

    fn now(&self) -> u64 {
        self.frozen.unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs())
    }

    /// Does something on the side and sends back what came of it.
    fn aside(&self, work: impl FnOnce(&dyn Machine) -> News + Send + 'static) {
        let (machine, tell, ctx) = (self.machine.clone(), self.tell.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = tell.send(work(&*machine));
            ctx.request_repaint();
        });
    }

    // ------------------------------------------------------------ taking a shot

    /// Asks for the keys again, after a start or a change.
    fn hear(&mut self) {
        let keys: Vec<(Job, Combo)> = Job::ALL.into_iter().flat_map(|job| self.prefs.keys_of(job).into_iter().map(move |key| (job, key))).collect();
        let (tell, ctx) = (self.tell.clone(), self.ctx.clone());
        let told = Arc::new(move |job| {
            let _ = tell.send(News::Key(job));
            ctx.request_repaint();
        });
        // The answers come in the same order.
        let asked: Vec<Combo> = keys.iter().map(|(_, key)| *key).collect();
        self.heard = asked.into_iter().zip(self.machine.hear(keys, self.prefs.before_others, told)).map(|(key, (_, how))| (key, how)).collect();
    }

    /// `pick` lets a window be pointed at instead of taking the one in front.
    pub(crate) fn start(&mut self, job: Job, pick: bool) {
        if job == Job::Unpin {
            self.machine.unpin_all();
            self.sound(Sound::Gone);
            return;
        }
        // While one is being taken, the key is most likely pressed twice by accident.
        if self.cover.is_some() || self.busy.is_some_and(|since| since.elapsed() < Duration::from_secs(15)) {
            return;
        }
        self.busy = Some(Instant::now());
        // One that's still fading is on the screen as well.
        let was_there = self.open || std::mem::take(&mut self.leaving) || self.panel.is_some() || self.card.is_some();
        self.card = None;
        if let Some(panel) = self.panel.take() {
            self.resume = Some(panel);
            self.window.gather();
        }
        self.put_away();
        self.window.hide();
        let wait = Duration::from_secs(self.prefs.delay.into()).max(Duration::from_millis(if was_there { GONE } else { 0 }));
        let (pointer, hide) = (self.prefs.pointer, self.prefs.hide_secrets);
        self.aside(move |machine| {
            std::thread::sleep(if machine.pretends() { Duration::ZERO } else { wait });
            News::Grabbed(job, machine.grab(pointer, hide))
        });
        self.picking = pick;
    }

    fn grabbed(&mut self, job: Job, grab: Grab) {
        let whole = grab.whole();
        let cut = match job {
            Job::Screen => Some(grab.screen(grab.pointer.0, grab.pointer.1)),
            Job::Everything => Some(whole),
            Job::Window if !self.picking => grab.front.or_else(|| grab.panes.iter().find(|pane| !pane.part).map(|pane| pane.area)).map(|area| area.meet(whole)),
            Job::Again => self.prefs.last.map(|area| area.moved(-grab.origin.0, -grab.origin.1).meet(whole)),
            _ => None,
        };
        let grab = Arc::new(grab);
        if let Some(area) = cut.filter(|area| !area.is_empty()) {
            return self.cut_out(job, grab, Cut::Square(area), Vec::new());
        }
        motion::settle(self.prefs.still);
        let (origin, size) = (grab.origin, (whole.wide(), whole.high()));
        self.cover = Some(Box::new(Cover::over(&self.ctx, grab, job, &self.prefs)));
        self.window.cover((origin.0, origin.1, size.0, size.1));
        self.ctx.request_repaint();
    }

    fn cut_out(&mut self, job: Job, grab: Arc<Grab>, cut: Cut, marks: Vec<Mark>) {
        let around = cut.around();
        let at = (around.left + grab.origin.0, around.top + grab.origin.1);
        if matches!(job, Job::Area | Job::Window | Job::Again) {
            self.prefs.last = Some(around.moved(grab.origin.0, grab.origin.1));
            self.keep_prefs();
        }
        let scale = self.prefs.scale;
        self.aside(move |_| {
            let mut picture = bake::bake(&grab.picture, &cut, &marks);
            if scale < 100 && job != Job::Words {
                let less = |many: u32| (many * scale / 100).max(1);
                picture = image::imageops::resize(&picture, less(picture.width()), less(picture.height()), image::imageops::FilterType::Lanczos3);
            }
            News::Cut(job, Taken { picture: Arc::new(picture), at, app: grab.app_at(around), saved: None, game: grab.game })
        });
    }

    fn was_cut(&mut self, job: Job, taken: Taken) {
        if self.prefs.shot_sound {
            self.sound(Sound::Shot);
        }
        if job == Job::Words {
            let (join, quiet) = (self.prefs.join, !self.prefs.to_clips);
            self.aside(move |machine| {
                News::Read(machine.read(&taken.picture).and_then(|lines| {
                    let words = lines.join(if join { " " } else { "\n" });
                    if words.trim().is_empty() { Err("No text there".into()) } else { machine.copy_words(&words, quiet).map(|()| words) }
                }))
            });
        } else if self.prefs.does(Task::Draw) {
            self.draw_on(taken);
        } else {
            self.carry(taken);
        }
    }

    /// Opens a picture on the capture screen, to draw on it.
    pub(crate) fn draw_on(&mut self, taken: Taken) {
        self.card = None;
        if let Some(panel) = self.panel.take() {
            self.resume = Some(panel);
            self.window.gather();
        }
        self.window.hide();
        motion::settle(self.prefs.still);
        let screen = platform::screen_in_use();
        self.cover = Some(Box::new(Cover::on(&self.ctx, taken, &self.prefs)));
        self.window.cover(screen);
        self.ctx.request_repaint();
    }

    /// Everything that was asked for after a shot, one after the other.
    fn carry(&mut self, taken: Taken) {
        let prefs = self.prefs.clone();
        let saves = prefs.does(Task::Save) || prefs.does(Task::SaveAs);
        if saves && prefs.naming == names::Naming::Number {
            self.prefs.number = self.prefs.number.wrapping_add(1).max(1);
            self.keep_prefs();
        }
        let at = self.now();
        self.aside(move |machine| {
            let mut taken = taken;
            let mut done = Done::default();
            let try_it = |result: Result<(), String>, wrong: &mut Option<String>| {
                let went = result.is_ok();
                if let Err(why) = result {
                    wrong.get_or_insert(why);
                }
                went
            };
            if prefs.does(Task::Copy) {
                done.copied = try_it(machine.copy_picture(&taken.picture, !prefs.to_clips), &mut done.wrong);
            }
            if saves {
                match save(machine, &prefs, &taken, prefs.does(Task::SaveAs), at) {
                    Ok(Some(shot)) => {
                        taken.saved = Some(shot.file.clone());
                        done.shot = Some(shot);
                    }
                    Ok(None) => {}
                    Err(why) => _ = try_it(Err(why), &mut done.wrong),
                }
            }
            if prefs.does(Task::Pin) {
                machine.pin((*taken.picture).clone(), taken.at, pin_look(&prefs));
            }
            if prefs.does(Task::Words) {
                match machine.read(&taken.picture) {
                    Ok(lines) if !lines.is_empty() => {
                        let words = lines.join(if prefs.join { " " } else { "\n" });
                        if try_it(machine.copy_words(&words, !prefs.to_clips), &mut done.wrong) {
                            done.words = Some(words);
                        }
                    }
                    Ok(_) => _ = try_it(Err("No text there".into()), &mut done.wrong),
                    Err(why) => _ = try_it(Err(why), &mut done.wrong),
                }
            }
            if let Some(file) = &taken.saved {
                if prefs.does(Task::Path) {
                    try_it(machine.copy_words(&file.to_string_lossy(), !prefs.to_clips), &mut done.wrong);
                }
                if prefs.does(Task::Show) {
                    machine.show(file);
                }
            }
            News::Carried(taken, done, true)
        });
    }

    fn carried(&mut self, taken: Taken, done: Done, first: bool) {
        let asks = self.prefs.asks();
        if let Some(shot) = done.shot {
            let file = shot.file.clone();
            if let Err(why) = self.shots.add(shot) {
                self.say_bad(why);
            }
            if self.prefs.find_words && done.words.is_none() {
                let picture = taken.picture.clone();
                self.aside(move |machine| News::Found(file, machine.read(&picture).unwrap_or_default().join("\n")));
            }
        }
        if first {
            let hushed = taken.game && !self.prefs.card_in_games && !asks && done.wrong.is_none();
            if (self.prefs.does(Task::Card) || asks || done.wrong.is_some()) && self.resume.is_none() && !hushed {
                self.card = Some(Card::of(&self.ctx, taken, done.copied, done.words, asks));
                self.lay_card();
            } else {
                self.come_back();
                if self.panel.is_some() && done.wrong.is_none() {
                    self.say(match (done.copied, taken.saved.is_some()) {
                        (true, true) => "Copied and saved",
                        (true, false) => "Copied",
                        (false, true) => "Saved",
                        _ => "Done",
                    });
                }
            }
        } else if let Some(card) = &mut self.card {
            card.taken = taken;
        }
        if let Some(why) = done.wrong {
            self.say_bad(why);
        }
    }

    /// The window that was open before the shot.
    fn come_back(&mut self) {
        if let Some(panel) = self.resume.take() {
            self.panel = Some(panel);
            (self.page, self.open) = (Page::Main, true);
            self.window.spread();
            self.size = Vec2::ZERO;
            self.ctx.request_repaint();
        }
    }

    fn lay_card(&mut self) {
        motion::settle(self.prefs.still);
        (self.toast, self.open, self.unseen, self.size) = (None, false, false, Vec2::ZERO);
        motion::begin(&self.ctx, opening());
        self.ctx.request_repaint();
    }

    /// Escape, or it's done.
    fn end_cover(&mut self) {
        self.cover = None;
        self.window.hide();
        self.busy = None;
    }

    fn take_news(&mut self) {
        while let Ok(news) = self.news.try_recv() {
            match news {
                News::Key(job) => self.start(job, false),
                News::Grabbed(job, Ok(grab)) => self.grabbed(job, grab),
                News::Grabbed(_, Err(why)) => {
                    self.busy = None;
                    self.tell_wrong(why);
                }
                News::Cut(job, taken) => {
                    self.busy = None;
                    self.was_cut(job, taken);
                }
                News::Drawn(taken) => {
                    self.busy = None;
                    self.sound(Sound::Done);
                    self.carry(taken);
                }
                News::Carried(taken, done, first) => self.carried(taken, done, first),
                News::Read(Ok(words)) => {
                    self.sound(Sound::Copy);
                    self.card = Some(Card::words(words));
                    self.lay_card();
                }
                News::Read(Err(why)) => self.tell_wrong(why),
                News::Found(file, words) => {
                    if let Some(shot) = self.shots.all.iter_mut().find(|shot| shot.file == file) {
                        shot.words = words;
                        let _ = self.shots.keep();
                    }
                }
                News::Thumb(file, picture) => {
                    let texture = picture.map(|picture| bake::texture(&self.ctx, "thumb", &picture));
                    self.thumbs.insert(file, texture);
                }
                News::Loaded(file, wish, Some(picture)) => {
                    let taken = Taken { picture: Arc::new(picture), at: platform::anchor().unwrap_or_default(), app: String::new(), saved: Some(file), game: false };
                    self.grant(wish, taken);
                }
                News::Loaded(..) => self.say_bad("That file can’t be opened"),
                News::Pressed(job, which, key) => {
                    self.asking = None;
                    match key {
                        Some(key) if key.is_safe() => {
                            self.prefs.set_key(job, which, Some(key));
                            self.keep_prefs();
                        }
                        Some(_) => self.say_bad("Add Ctrl, Alt or Win to that key"),
                        None => {}
                    }
                    self.hear();
                }
                News::Folder(folder) => {
                    if folder.is_some() {
                        self.prefs.folder = folder;
                        self.keep_prefs();
                    }
                }
                News::Said(Ok(words)) => {
                    self.sound(Sound::Copy);
                    self.say(words);
                }
                News::Said(Err(why)) => self.say_bad(why),
            }
        }
    }

    /// Something went wrong while nothing of the app was open.
    fn tell_wrong(&mut self, why: String) {
        if self.resume.is_some() {
            self.come_back();
            self.say_bad(why);
        } else {
            self.sound(Sound::No);
            self.card = Some(Card::wrong(why));
            self.lay_card();
        }
    }

    // ------------------------------------------------------------ what's wanted with a shot that's there

    /// From a button on the card or in the list.
    pub(crate) fn grant(&mut self, wish: card::Wish, taken: Taken) {
        use card::Wish;
        let prefs = self.prefs.clone();
        let at = self.now();
        match wish {
            Wish::Draw => self.draw_on(taken),
            Wish::Copy => self.aside(move |machine| News::Said(machine.copy_picture(&taken.picture, !prefs.to_clips).map(|()| "Copied"))),
            Wish::Pin => {
                self.machine.pin((*taken.picture).clone(), taken.at, pin_look(&prefs));
                self.sound(Sound::Pin);
                self.say("Pinned");
            }
            Wish::Words => self.aside(move |machine| {
                News::Said(machine.read(&taken.picture).and_then(|lines| if lines.is_empty() { Err("No text there".into()) } else { machine.copy_words(&lines.join(if prefs.join { " " } else { "\n" }), !prefs.to_clips).map(|()| "Text copied") }))
            }),
            Wish::Save => {
                self.aside(move |machine| match save(machine, &prefs, &taken, false, at) {
                    Ok(shot) => {
                        let taken = Taken { saved: shot.as_ref().map(|shot| shot.file.clone()), ..taken };
                        News::Carried(taken, Done { shot, ..Default::default() }, false)
                    }
                    Err(why) => News::Said(Err(why)),
                });
                self.say("Saved");
            }
        }
    }

    /// The same for one from the list, which has to be opened first. What it's for matters: drawing changes what's in it.
    fn grant_file(&self, wish: card::Wish, file: PathBuf) {
        self.aside(move |_| {
            let picture = image::open(&file).ok().map(|picture| picture.to_rgba8());
            News::Loaded(file, wish, picture)
        });
    }

    /// Small pictures for the list, made on the side and only once.
    pub(crate) fn thumb(&mut self, file: &Path) -> Option<TextureHandle> {
        if let Some(there) = self.thumbs.get(file) {
            return there.clone();
        }
        self.thumbs.insert(file.to_owned(), None);
        let file = file.to_owned();
        self.aside(move |_| {
            let small = image::open(&file).ok().map(|picture| {
                let picture = picture.to_rgba8();
                let part = (440.0 / picture.width() as f32).max(280.0 / picture.height() as f32).min(1.0);
                let less = |many: u32| ((many as f32 * part) as u32).clamp(1, 2048);
                image::imageops::thumbnail(&picture, less(picture.width()), less(picture.height()))
            });
            News::Thumb(file, small)
        });
        None
    }

    fn look_after_shots(&mut self) {
        if self.shots.check(|file| file.exists()) {
            let _ = self.shots.keep();
        }
    }

    // ------------------------------------------------------------ what comes in from outside

    fn take_events(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Opened { menu } => {
                    motion::settle(self.prefs.still);
                    self.card = None;
                    self.page = if menu { Page::Menu } else { Page::Main };
                    // If it closed with a button held down, nobody heard it being let go.
                    self.ctx.input_mut(|i| i.pointer = Default::default());
                    (self.hushed, self.unseen, self.open, self.toast) = (false, true, true, None);
                    (self.opened, self.had_focus, self.size) = (Instant::now(), false, Vec2::ZERO);
                    self.leaving = false;
                    if !self.machine.pretends() {
                        self.along = platform::starts_with_windows();
                    }
                    self.look_after_shots();
                    let here = platform::anchor();
                    if self.prefs.anchor != here {
                        self.prefs.anchor = here;
                        self.keep_prefs();
                    }
                    if !menu {
                        match self.prefs.icon_click {
                            snap::prefs::IconClick::Popup => {}
                            snap::prefs::IconClick::Area => self.start(Job::Area, false),
                            snap::prefs::IconClick::Shots => self.open_window(window::Section::Shots),
                        }
                    }
                }
                Event::Shown if self.open => {
                    self.unseen = false;
                    self.drawn = self.page;
                    motion::begin(&self.ctx, opening());
                    self.sound(Sound::Open);
                }
                Event::Closed => {
                    self.card = None;
                    self.put_away();
                }
                Event::Beside if self.open && self.panel.is_none() && self.cover.is_none() && self.card.is_none() => self.close(),
                Event::Middle => self.start(Job::Area, false),
                Event::Shown | Event::Beside | Event::Due | Event::Locked => {}
            }
        }
        self.take_news();
    }

    fn keep_prefs(&mut self) {
        if let Err(why) = self.prefs.save(&self.folder.join("settings.json")) {
            self.say_bad(format!("Not saved. {why}"));
        }
    }

    fn say(&mut self, words: impl Into<String>) {
        self.toast = Some(Toast { words: words.into(), bad: false, since: Instant::now() });
    }

    fn sound(&self, sound: Sound) {
        if self.prefs.sounds > 0 {
            sound.play(self.prefs.sounds.min(100));
            #[cfg(test)]
            self.sounded.borrow_mut().push(sound);
        }
    }

    fn say_bad(&mut self, words: impl Into<String>) {
        self.sound(Sound::No);
        self.toast = Some(Toast { words: words.into(), bad: true, since: Instant::now() });
    }

    // ------------------------------------------------------------ a frame

    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.cover.is_none() {
                self.close();
            }
        }
        if self.cover.is_some() {
            return self.draw_cover(ui);
        }
        if self.card.is_some() {
            return self.draw_card(ui);
        }
        if self.panel.is_some() {
            self.draw_window(ui);
            if self.panel.is_some() {
                let size = (WINDOW * ctx.pixels_per_point()).round();
                self.window.centre((size.x as i32, size.y as i32));
            }
            return;
        }
        // It goes a little faster than it came.
        let left_over = if self.leaving { motion::run(&ctx, closing(), motion::QUICK).map_or(0.0, |gone| 1.0 - motion::ease(gone / motion::QUICK)) } else { 1.0 };
        if left_over == 0.0 {
            self.leaving = false;
            return self.window.hide();
        }
        let whole = self.whole();
        let sheet = Rect::from_min_size(Pos2::ZERO, whole).shrink(ROOM);
        let (focused, escape, beside) = ctx.input(|i| {
            let beside = i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|at| !sheet.contains(at));
            (i.viewport().focused == Some(true), i.key_pressed(Key::Escape), beside)
        });
        let left = !focused && self.had_focus && self.opened.elapsed() > Duration::from_millis(250);
        if focused && !self.had_focus {
            self.had_focus = true;
            platform::has_focus();
        }
        let gone = self.open && (escape || beside || left);
        if gone {
            self.close();
        } else if self.open && !focused && self.had_focus {
            ctx.request_repaint_after(Duration::from_millis(260).saturating_sub(self.opened.elapsed()));
        }
        let open = if self.unseen { 0.0 } else { motion::run(&ctx, opening(), motion::SMOOTH).map_or(1.0, |gone| motion::ease(gone / motion::SMOOTH)) };
        if std::mem::replace(&mut self.drawn, self.page) != self.page {
            motion::begin(&ctx, flipped());
            self.sound(Sound::Page);
        }
        let flip = motion::run(&ctx, flipped(), motion::SMOOTH).map_or(1.0, |gone| motion::ease(gone / motion::SMOOTH));
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            let sheet = sheet.translate(vec2(0.0, motion::near(ui.ctx(), 8.0 * (1.0 - open) + 4.0 * (1.0 - left_over))));
            ui.multiply_opacity(open * left_over);
            look::sheet(ui.painter(), sheet);
            // Another page of the popup comes in while its box is already there.
            let mut page = part(ui, ui.max_rect());
            page.multiply_opacity(flip);
            let whole = std::mem::replace(ui, page);
            match self.page {
                Page::Menu => self.menu(ui, sheet),
                Page::Main => self.main(ui, sheet),
            }
            *ui = whole;
            self.draw_toast(ui, sheet);
        });
        if self.panel.is_some() || self.cover.is_some() || !self.open {
            // It's another window from the next frame on, or none.
            return;
        }
        let size = (self.whole() * ctx.pixels_per_point()).round();
        if size != self.size {
            self.size = size;
            ctx.request_repaint();
        }
        if !self.hushed {
            self.window.place(Some((size.x as i32, size.y as i32)));
        }
    }

    fn draw_toast(&mut self, ui: &egui::Ui, area: Rect) {
        let Some(toast) = &self.toast else { return };
        let long = if toast.bad { 5.0 } else { 2.2 };
        let gone = toast.since.elapsed().as_secs_f32();
        if gone > long {
            self.toast = None;
            return;
        }
        ui.ctx().request_repaint_after(Duration::from_secs_f32((long - 0.2 - gone).max(0.016)));
        let there = if motion::calm() { 1.0 } else { motion::ease(gone / 0.14).min((long - gone) / 0.2).clamp(0.0, 1.0) };
        let mut painter = ui.painter().clone();
        painter.multiply_opacity(there);
        let ink = if toast.bad { WARM } else { TEXT };
        let mut job = egui::text::LayoutJob::simple(toast.words.clone(), bold(13.0), ink, area.width() - 56.0);
        job.halign = egui::Align::Center;
        let galley = painter.layout_job(job);
        let size = galley.size() + vec2(30.0, 17.0);
        let rect = Rect::from_center_size(pos2(area.center().x, area.bottom() - 14.0 - size.y / 2.0 + 4.0 * (1.0 - there)), size);
        painter.add(look::SHADOW.as_shape(rect, round(12.0)));
        painter.rect(rect, round(12.0), RAISED, Stroke::new(1.0, white(26)), egui::StrokeKind::Inside);
        painter.galley(pos2(rect.center().x, rect.center().y - galley.size().y / 2.0), galley, ink);
    }

    fn close(&mut self) {
        self.put_away();
        if self.panel.take().is_some() {
            self.window.gather();
            self.page = Page::Main;
            if self.asking.take().is_some() {
                self.hear();
            }
        } else if motion::calm() || self.unseen {
            self.window.hide();
        } else {
            // Whoever types on right away shouldn't have to wait for that.
            self.window.give_back();
            self.leaving = true;
            motion::begin(&self.ctx, closing());
        }
    }

    fn put_away(&mut self) {
        (self.had_focus, self.open) = (false, false);
    }

    fn open_window(&mut self, section: window::Section) {
        self.panel = Some(window::Panel::at(section));
        (self.page, self.open, self.toast) = (Page::Main, true, None);
        self.look_after_shots();
        self.window.spread();
        self.size = Vec2::ZERO;
        self.ctx.request_repaint();
    }

    fn flip_along(&mut self) {
        if self.machine.pretends() {
            self.along = !self.along;
            return;
        }
        if platform::set_starts_with_windows(!self.along).is_err() {
            self.say_bad("Windows refused that");
        }
        self.along = platform::starts_with_windows();
    }

    fn quit(&mut self) {
        self.window.hide();
        platform::leave()
    }

    /// Where shots are saved.
    fn shots_folder(&self) -> PathBuf {
        self.prefs.folder.clone().unwrap_or_else(|| self.machine.pictures().join(NAME))
    }
}

fn pin_look(prefs: &Prefs) -> PinLook {
    PinLook { edge: prefs.pin_edge, shadow: prefs.pin_shadow, solid: prefs.pin_solid, step: prefs.pin_step, still: motion::calm(), quiet: !prefs.to_clips }
}

/// Writes the picture to disk under a new name. None if nobody wanted to say where.
fn save(machine: &dyn Machine, prefs: &Prefs, taken: &Taken, ask: bool, at: u64) -> Result<Option<Shot>, String> {
    let (wide, high) = taken.picture.dimensions();
    let mut bytes = encode(&taken.picture, prefs.format, prefs.quality)?;
    let mut ending = if prefs.format == Format::Png { "png" } else { "jpg" };
    if prefs.format == Format::Png && prefs.jpg_over > 0 && bytes.len() as u64 > u64::from(prefs.jpg_over) << 20 {
        (bytes, ending) = (encode(&taken.picture, Format::Jpg, prefs.quality)?, "jpg");
    }
    let when = machine.when();
    let base = prefs.folder.clone().unwrap_or_else(|| machine.pictures().join(NAME));
    let folder = names::folder(&base, prefs.sub, when, &taken.app);
    let name = names::name(prefs.naming, when, &taken.app, prefs.number, at ^ (u64::from(wide) << 40) ^ (u64::from(std::process::id()) << 20) ^ 0x9E37_79B9_7F4A_7C15);
    let mut file = names::free(&folder, &name, ending, |path| path.exists());
    if ask {
        let Some(chosen) = machine.ask_file(&file) else { return Ok(None) };
        file = chosen.with_extension(ending);
    }
    snap::disk::write(&file, &bytes)?;
    Ok(Some(Shot { file, at, wide, high, app: taken.app.clone(), words: String::new() }))
}

fn encode(picture: &RgbaImage, format: Format, quality: u8) -> Result<Vec<u8>, String> {
    use image::{ExtendedColorType, ImageEncoder, codecs};
    let mut bytes = Vec::new();
    let clear = picture.pixels().any(|dot| dot[3] < 255);
    let plain = || {
        // A JPG has no see-through dots, so those turn white. A PNG only keeps them if there are any.
        let on_white = |c: u8, a: u8| ((u16::from(c) * u16::from(a) + 255 * (255 - u16::from(a))) / 255) as u8;
        picture.pixels().flat_map(|dot| [0, 1, 2].map(|c| on_white(dot[c], dot[3]))).collect::<Vec<u8>>()
    };
    let (wide, high) = picture.dimensions();
    let done = match format {
        Format::Jpg => codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality.clamp(10, 100)).write_image(&plain(), wide, high, ExtendedColorType::Rgb8),
        Format::Png => {
            let encoder = codecs::png::PngEncoder::new_with_quality(&mut bytes, codecs::png::CompressionType::Fast, codecs::png::FilterType::Adaptive);
            if clear { encoder.write_image(picture.as_raw(), wide, high, ExtendedColorType::Rgba8) } else { encoder.write_image(&plain(), wide, high, ExtendedColorType::Rgb8) }
        }
    };
    done.map(|()| bytes).map_err(|e| format!("Couldn’t save: {e}"))
}

impl eframe::App for App {
    /// Also runs while everything is hidden.
    fn logic(&mut self, _: &egui::Context, _: &mut eframe::Frame) {
        self.take_events();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.draw(ui);
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }
}

/// How far something on a page is in its place, from 0 to 1. The first is there before the next.
fn enter(entering: Option<f32>, at: usize) -> f32 {
    entering.map_or(1.0, |gone| motion::ease((gone - at.min(12) as f32 * 0.022) / motion::SMOOTH))
}

fn closing() -> Id {
    Id::unique("closing")
}

/// The capture screen comes up.
fn covered() -> Id {
    Id::unique("covered")
}

/// The popup's other page.
fn flipped() -> Id {
    Id::unique("flipped")
}

fn opening() -> Id {
    Id::unique("opening")
}

/// How far the wheel turned in this frame, up being more.
fn notches(ctx: &egui::Context) -> f32 {
    ctx.input(|i| {
        let turned = i.events.iter().filter_map(|event| match event {
            egui::Event::MouseWheel { unit, delta, .. } => Some(match unit {
                egui::MouseWheelUnit::Point => delta.y / 50.0,
                egui::MouseWheelUnit::Line => delta.y,
                egui::MouseWheelUnit::Page => delta.y * 5.0,
            }),
            _ => None,
        });
        turned.sum()
    })
}

/// A list that may be longer than its room. The wheel moves it over `area`. Gives back how far down it is.
fn roll(ui: &egui::Ui, id: Id, scroll: &mut f32, area: Rect, all: f32, step: f32) -> f32 {
    let more = (all - area.height()).max(0.0);
    if more > 0.0 && ui.rect_contains_pointer(area) {
        *scroll -= notches(ui.ctx()) * step;
    }
    *scroll = scroll.clamp(0.0, more);
    motion::follow(ui.ctx(), id, *scroll, motion::QUICK).min(more)
}

fn scroll_bar(painter: &Painter, area: Rect, all: f32, at: f32) {
    let more = all - area.height();
    if more > 0.5 {
        let track = Rect::from_min_max(pos2(area.right() - 6.0, area.top() + 6.0), pos2(area.right() - 3.0, area.bottom() - 6.0));
        let long = track.height() * area.height() / all;
        painter.rect_filled(Rect::from_min_size(track.min + vec2(0.0, (track.height() - long) * at / more), vec2(3.0, long)), round(2.0), white(46));
    }
}
