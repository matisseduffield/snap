//! The popup, the window, the capture screen and the card: what they know, and what happens when something is pressed. How they look is
//! in the files below. All of them are the same window, as only one is ever there.

use eframe::egui::{self, Color32, Id, Key, Painter, PointerButton, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2, pos2, vec2};
use image::RgbaImage;
use popup::{
    look::{self, BLUE, QUIET, ROOM, TEXT, WIDTH, bold, medium, white},
    menu::{self, Choice},
    motion, notice, paint,
    platform::{self, Event, Window},
    pull,
    sound::Sound,
};
use snap::{
    NAME, bake,
    film::{Made, Rolling},
    icons::Icon,
    keys::{Combo, Heard, Job},
    machine::{self, Grab, Machine, PinLook},
    marks::{Box2, Cut, Mark},
    names,
    prefs::{Format, Prefs, Task},
    scroll::Long,
    shots::{Shot, Shots},
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, Weak, mpsc},
    time::{Duration, Instant},
};

mod card;
mod cover;
mod cut;
mod film;
mod link;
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
use film::Film;
use link::How;
use popup_page::square;
use parts::*;

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// What each version brought. The newest is on the About page.
const CHANGELOG: &str = include_str!("../CHANGELOG.md");
const MARGIN: f32 = 8.0;
pub const WINDOW: Vec2 = vec2(860.0, 580.0);
/// How long the popup takes to be gone from the screen before that's shot.
const GONE: u64 = 180;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Main,
    Menu,
    /// What the new version brings.
    News,
}

/// A finished picture and where it came from.
#[derive(Clone, Default)]
pub struct Taken {
    pub picture: Arc<RgbaImage>,
    /// Where its corner was on the desktop.
    pub at: (i32, i32),
    pub app: String,
    pub saved: Option<PathBuf>,
    /// Something else is filling the screen, most likely a game.
    pub game: bool,
    /// The picture is only the first of a recording, which is this many seconds and bytes.
    pub reel: Option<(u32, u64)>,
    /// It worked, but not quite.
    pub note: Option<String>,
    /// How often the clipboard had changed when Snap was last done with it for this one.
    pub copies: u32,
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
    /// The recording with that number has begun.
    Rolls(u32, Result<Box<dyn Rolling>, String>),
    Filmed(Result<Made, String>),
    /// A part of that recording was made a file of its own. Whether the whole one was on the clipboard.
    Trimmed(PathBuf, bool, Result<Made, String>),
    /// The whole one was thrown away, or it couldn't be.
    Binned(PathBuf, bool),
    /// A scrolling shot is this high by now, and then it's done.
    Scrolled(u32),
    Tall(Result<Long, String>),
    /// A shot was sent to where links are made.
    Linked(link::Sent, Result<snap::share::Link, String>),
    /// What's on the clipboard now that this shot has a link. None if something else was copied meanwhile.
    Onboard(Arc<RgbaImage>, Result<Option<&'static str>, String>),
    /// Somebody wanted the picture, or only its link. And how often the clipboard had changed after that.
    Recopied(Arc<RgbaImage>, u32, Result<&'static str, String>),
    /// What came of sending a made-up picture.
    Tested(Result<String, String>),
    /// An upload file was opened. None if nobody chose one.
    Place(Option<Result<snap::share::custom::Custom, String>>),
    /// A shot isn't online any more, or it still is.
    Undone(PathBuf, Result<(), String>),
    Read(Result<String, String>),
    /// What's written on a shot that was saved.
    Found(PathBuf, String),
    Thumb(PathBuf, Option<RgbaImage>),
    /// The files of shots that aren't there any more.
    Gone(Vec<PathBuf>),
    /// A shot from the list, whole again, and what's wanted with it.
    Loaded(PathBuf, card::Wish, Option<RgbaImage>),
    Pressed(Job, usize, Option<Combo>),
    Folder(Option<PathBuf>),
    Said(Result<&'static str, String>),
    /// It's time for another look at the settings and the list, and this is how long the last wait was.
    Again(Duration),
    /// Something else wants Snap to stop, and hears from here when nothing would be lost any more.
    Leave(mpsc::Sender<()>),
    /// It didn't get to the end of what it was doing.
    Broke,
}

/// One of four that may open a whole shot at the same time. They're large until they're made small, and a list has many.
struct Turn;

static TURNS: (Mutex<u32>, std::sync::Condvar) = (Mutex::new(4), std::sync::Condvar::new());

impl Turn {
    fn take() -> Self {
        let left = TURNS.0.lock().unwrap_or_else(|broken| broken.into_inner());
        *TURNS.1.wait_while(left, |left| *left == 0).unwrap_or_else(|broken| broken.into_inner()) -= 1;
        Self
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        *TURNS.0.lock().unwrap_or_else(|broken| broken.into_inner()) += 1;
        TURNS.1.notify_one();
    }
}

struct Toast { words: String, bad: bool, since: Instant }

pub struct App {
    ctx: egui::Context,
    window: Window,
    /// How much of the screen the settings can have, in its own dots. None if that isn't known.
    room: fn(Window) -> Option<(i32, i32)>,
    folder: PathBuf,
    machine: Arc<dyn Machine>,
    events: mpsc::Receiver<Event>,
    tell: mpsc::Sender<News>,
    news: mpsc::Receiver<News>,
    /// Held by everything that's saving a shot right now.
    saving: Arc<()>,
    prefs: Prefs,
    /// There are settings, but they couldn't be read yet.
    unread: bool,
    /// Whether the icon was pressed somewhere else than what's written down.
    elsewhere: bool,
    shots: Shots,
    /// Each with when it was last wanted, counted by `wanted`.
    thumbs: HashMap<PathBuf, (Option<TextureHandle>, u64)>,
    wanted: u64,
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
    film: Option<Film>,
    /// How many recordings there were.
    films: u32,
    /// Ends what's being cut right now.
    cutting: Option<Arc<std::sync::atomic::AtomicBool>>,
    card: Option<Card>,
    /// Cards that still want an answer, and came while something else was open. They're next.
    held: Vec<Card>,
    /// A shot is on its way, and another key press waits for it.
    busy: Option<Instant>,
    /// The window was open before the shot, and comes back after it.
    resume: Option<window::Panel>,
    toast: Option<Toast>,
    along: bool,
    /// Those that a link is being made for, with their files if they have one.
    sending: Vec<(Arc<RgbaImage>, Option<PathBuf>)>,
    /// Those that were never saved but have a link: a picture that's still around somewhere, and what the list says of it.
    loose: Vec<(Weak<RgbaImage>, Shot)>,

    unseen: bool,
    hushed: bool,
    open: bool,
    opened: Instant,
    had_focus: bool,
    /// The popup has closed, and is still fading.
    leaving: bool,
    size: Vec2,
    updates: renew::Updates,
    /// It lets go of its keys while a new version starts.
    without_keys: bool,
    /// For tests and pictures: the time it is.
    frozen: Option<u64>,
    #[cfg(test)]
    sounded: std::cell::RefCell<Vec<Sound>>,
}

/// The app's own picture, for the bar. While something's being recorded it's what stops that.
fn tray_picture(films: bool) -> platform::Picture {
    let size = platform::icon_size();
    let ctx = egui::Context::default();
    let mut picture = RgbaImage::new(size as u32, size as u32);
    let room = Rect::from_min_size(Pos2::ZERO, Vec2::splat(size as f32));
    let out = ctx.clone().run_ui(egui::RawInput { screen_rect: Some(room), ..Default::default() }, |ui| {
        let painter = ui.ctx().layer_painter(egui::LayerId::background());
        if films {
            painter.circle_filled(room.center(), room.width() * 0.46, film::HOT);
            painter.rect_filled(room.shrink(room.width() * 0.33), room.width() * 0.06, Color32::WHITE);
        } else {
            // Without its tile, and a little bigger.
            frame_and_sun(&painter, room.expand(size as f32 * 0.16));
        }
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
        // The one with a made-up screen isn't the one to replace.
        if !app.machine.pretends() {
            app.updates = notice::begin(&cc.egui_ctx, NAME, VERSION, &["settings.json", "shots.json", "places.key"]);
        }
        app.read_later(Duration::from_secs(5));
        pull::remember(&platform::data_folder());
        platform::set_anchor(app.prefs.anchor);
        platform::set_icon(tray_picture(false), NAME.into());
        let waker = cc.egui_ctx.clone();
        platform::start_shell(window, move |event| {
            let _ = tell.send(event);
            waker.request_repaint();
        });
        #[cfg(target_os = "linux")]
        {
            let (tell, waker) = (app.tell.clone(), cc.egui_ctx.clone());
            platform::when_told(move |word| {
                if let Some((_, job)) = snap::keys::WORDS.iter().find(|(one, _)| *one == word) {
                    let _ = tell.send(News::Key(*job));
                    waker.request_repaint();
                }
            });
        }
        let (tell, waker) = (app.tell.clone(), cc.egui_ctx.clone());
        popup::ending::before_leaving(move || {
            // There's nothing to finish once a new version takes over.
            if !platform::is_aside() {
                let (done, over) = mpsc::channel();
                let _ = tell.send(News::Leave(done));
                waker.request_repaint();
                // A little longer than `finish` ever takes.
                let _ = over.recv_timeout(Duration::from_secs(75));
            }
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
            app.look_outside();
            app.asks_again();
            motion::begin(&cc.egui_ctx, opening());
        }
        app
    }

    fn with(ctx: egui::Context, window: Window, folder: PathBuf, machine: Arc<dyn Machine>, events: mpsc::Receiver<Event>) -> Self {
        let (tell, news) = mpsc::channel();
        let prefs = Prefs::load(&folder.join("settings.json"));
        Self {
            unread: prefs.is_err(),
            elsewhere: false,
            updates: notice::asleep(NAME, VERSION, &folder),
            without_keys: false,
            ctx,
            window,
            room: Window::room,
            prefs: prefs.unwrap_or_default(),
            shots: Shots::load(folder.join("shots.json")),
            folder,
            machine,
            events,
            tell,
            news,
            saving: Arc::default(),
            thumbs: HashMap::new(),
            wanted: 0,
            heard: HashMap::new(),
            asking: None,
            sending: Vec::new(),
            loose: Vec::new(),
            picking: false,
            page: Page::Main,
            drawn: Page::Main,
            entering: None,
            panel: None,
            cover: None,
            film: None,
            films: 0, cutting: None,
            card: None,
            held: Vec::new(),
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
        self.aside_with((), work);
    }

    /// Keeps `held` until the news is sent.
    fn aside_with(&self, held: impl Send + 'static, work: impl FnOnce(&dyn Machine) -> News + Send + 'static) {
        let (machine, tell, ctx) = (self.machine.clone(), self.tell.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            // Whatever breaks, the next shot has to go on.
            let news = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&*machine))).unwrap_or(News::Broke);
            let _ = tell.send(news);
            drop(held);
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
        if self.film_hears(job) {
            return;
        }
        // While one is being taken, the key is most likely pressed twice by accident.
        if self.cover.is_some() || self.busy.is_some_and(|since| since.elapsed() < Duration::from_secs(15)) {
            return;
        }
        self.busy = Some(Instant::now());
        // One that's still fading is on the screen as well.
        let was_there = self.open || std::mem::take(&mut self.leaving) || self.panel.is_some() || self.card.is_some();
        // One that still asks comes back after this shot.
        self.held.extend(self.card.take().filter(Card::waits));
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
        // What comes next is on the screen soon, so the graphics card gets ready meanwhile.
        popup::run::soon();
        self.picking = pick;
    }

    fn grabbed(&mut self, job: Job, grab: Grab) {
        let whole = grab.whole();
        let cut = match job {
            Job::Screen => Some(grab.screen(grab.pointer.0, grab.pointer.1)),
            Job::Everything => Some(whole),
            Job::Window if !self.picking => grab.front.map_or_else(|| grab.panes.iter().filter(|pane| !pane.part).find_map(|pane| grab.seen(pane.area)), |front| grab.seen(front)),
            Job::Again => self.prefs.last.map(|area| area.moved(-grab.origin.0, -grab.origin.1).meet(whole)),
            _ => None,
        };
        let grab = Arc::new(grab);
        if let Some(area) = cut.filter(|area| !area.is_empty()) {
            return self.cut_out(job, grab, Cut::Square(area), Vec::new());
        }
        if self.open {
            // The popup was opened meanwhile, and stays.
            self.busy = None;
            return;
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
        let last = around.moved(grab.origin.0, grab.origin.1);
        let scale = self.prefs.scale;
        self.aside_with(self.saving.clone(), move |_| {
            let mut picture = bake::bake(&grab.picture, &cut, &marks);
            if scale < 100 && job != Job::Words {
                let less = |many: u32| (many * scale / 100).max(1);
                picture = image::imageops::resize(&picture, less(picture.width()), less(picture.height()), image::imageops::FilterType::Lanczos3);
            }
            News::Cut(job, Taken { picture: Arc::new(picture), at, app: grab.app_at(around), game: grab.game, ..Default::default() })
        });
        // The shot doesn't wait for that.
        if matches!(job, Job::Area | Job::Window | Job::Again) {
            self.prefs.last = Some(last);
            self.keep_prefs();
        }
    }

    fn was_cut(&mut self, job: Job, taken: Taken) {
        self.shutter();
        if job == Job::Words {
            let (join, quiet) = (self.prefs.join, !self.prefs.to_clips);
            self.aside(move |machine| {
                News::Read(machine.read(&taken.picture).and_then(|lines| {
                    let words = lines.join(if join { " " } else { "\n" });
                    if words.trim().is_empty() { Err("No text there".into()) } else { machine.copy_words(&words, quiet).map(|()| words) }
                }))
            });
        } else if self.prefs.does(Task::Draw) && !self.open {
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
        // Nobody waits for a question that may never be answered.
        let held = prefs.does(Task::Save).then(|| self.saving.clone());
        self.aside_with(held, move |machine| {
            let mut taken = taken;
            let mut done = Done::default();
            taken.copies = machine.copies();
            let try_it = |result: Result<(), String>, wrong: &mut Option<String>| {
                let went = result.is_ok();
                if let Err(why) = result {
                    wrong.get_or_insert(why);
                }
                went
            };
            if prefs.does(Task::Copy) {
                done.copied = try_it(machine.copy_picture(&taken.picture, !prefs.to_clips), &mut done.wrong);
                taken.copies = machine.copies();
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
                            taken.copies = machine.copies();
                        }
                    }
                    Ok(_) => _ = try_it(Err("No text there".into()), &mut done.wrong),
                    Err(why) => _ = try_it(Err(why), &mut done.wrong),
                }
            }
            if let Some(file) = &taken.saved {
                if prefs.does(Task::Path) {
                    try_it(machine.copy_words(&file.to_string_lossy(), !prefs.to_clips), &mut done.wrong);
                    taken.copies = machine.copies();
                }
                if prefs.does(Task::Show) {
                    machine.show(file);
                }
            }
            News::Carried(taken, done, true)
        });
    }

    fn carried(&mut self, mut taken: Taken, mut done: Done, first: bool) {
        let asks = self.prefs.asks();
        let copied = done.copied;
        let note = taken.note.take();
        if let Some(mut shot) = done.shot.take() {
            let file = shot.file.clone();
            // It may have been saved over another one.
            self.thumbs.remove(&file);
            self.take_link(&taken.picture, &mut shot);
            if let Err(why) = self.shots.add(shot) {
                done.wrong.get_or_insert(why);
            }
            if self.prefs.find_words && done.words.is_none() {
                let picture = taken.picture.clone();
                self.aside(move |machine| News::Found(file, machine.read(&picture).unwrap_or_default().join("\n")));
            }
        }
        // A shot that Snap asks about waits for the answer.
        let sends = first && !asks && self.prefs.does(Task::Link);
        let sent = sends.then(|| taken.clone());
        if first {
            let hushed = taken.game && !self.prefs.card_in_games && !asks && done.wrong.is_none();
            // One that asks comes before the window does, or nobody would hear of the shot again.
            if asks || (self.prefs.does(Task::Card) || done.wrong.is_some() || note.is_some()) && self.resume.is_none() && !hushed && !self.open {
                self.lay_card(Card::of(&self.ctx, taken, done.copied, done.words, asks));
            } else {
                self.come_back();
                if self.open && done.wrong.is_none() {
                    self.say(match (done.copied, taken.saved.is_some()) {
                        (true, true) => "Copied and saved",
                        (true, false) => "Copied",
                        (false, true) => "Saved",
                        _ => "Done",
                    });
                }
            }
        } else {
            // By now the card may be that of another shot.
            if let Some(card) = self.card.as_mut().filter(|card| Arc::ptr_eq(&card.taken.picture, &taken.picture)) {
                // It may have been copied since that began.
                card.taken = Taken { copies: card.taken.copies, ..taken };
            }
            self.say("Saved");
        }
        if let Some(why) = done.wrong {
            self.say_bad(why);
        } else if let Some(note) = note {
            self.say(note);
        }
        if let Some(taken) = sent {
            self.make_link(taken, How::After { copied });
        }
    }

    /// The window that was open before the shot.
    fn come_back(&mut self) {
        // Not while the next shot is taken. It comes after that one.
        if self.busy.is_some() || self.cover.is_some() {
            return;
        }
        if let Some(panel) = self.resume.take() {
            self.panel = Some(panel);
            (self.page, self.open) = (Page::Main, true);
            self.window.spread();
            self.size = Vec2::ZERO;
            self.ctx.request_repaint();
        }
    }

    /// In the corner. Not while something else is open or another shot is taken: it would be on that one. Then only a card that asks
    /// something still comes later.
    fn lay_card(&mut self, mut card: Card) {
        // One that comes back is drawn anew before its window is seen.
        card.frames = 0;
        if self.open || self.busy.is_some() || self.cover.is_some() {
            return self.held.extend(Some(card).filter(Card::waits));
        }
        self.held.extend(self.card.take().filter(Card::waits));
        self.card = Some(card);
        motion::settle(self.prefs.still);
        (self.toast, self.open, self.unseen, self.size) = (None, false, false, Vec2::ZERO);
        motion::begin(&self.ctx, opening());
        self.ctx.request_repaint();
    }

    /// Nothing's open any more, so a card that had to wait comes now.
    fn next_card(&mut self) {
        if self.elsewhere && !self.unread {
            self.keep_prefs();
        }
        if let Some(card) = self.held.pop() {
            self.lay_card(card);
        } else {
            self.film_again();
        }
    }

    /// Escape, or it's done.
    fn end_cover(&mut self) {
        self.cover = None;
        self.window.hide();
        self.busy = None;
        self.film_again();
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
                News::Rolls(which, began) => self.rolls(which, began),
                News::Filmed(made) => self.filmed(made),
                News::Trimmed(file, copied, made) => self.trimmed(&file, copied, made),
                News::Binned(file, gone) => self.binned(&file, gone),
                News::Scrolled(high) => self.scrolled(high),
                News::Tall(long) => self.tall(long),
                News::Linked(sent, made) => self.was_linked(sent, made),
                News::Onboard(picture, how) => self.link_is_ready(&picture, how),
                News::Recopied(picture, copies, how) => {
                    if let (Some(card), Ok(words)) = (self.card_of(&picture), &how) {
                        card.taken.copies = copies;
                        card.copied(Some(words));
                    }
                    let _ = self.tell.send(News::Said(how));
                }
                News::Tested(how) => self.was_tested(how),
                News::Place(found) => self.place_found(found),
                News::Undone(file, how) => self.was_undone(&file, how),
                News::Read(Ok(words)) => {
                    self.sound(Sound::Copy);
                    if self.open {
                        self.say("Text copied");
                    } else {
                        self.lay_card(Card::words(words));
                    }
                }
                News::Read(Err(why)) => self.tell_wrong(why),
                News::Found(file, words) => {
                    if let Some(shot) = self.shots.all.iter_mut().find(|shot| shot.file == file) {
                        shot.words = words;
                        let _ = self.shots.keep();
                    }
                }
                News::Gone(files) if files.is_empty() => {}
                News::Gone(files) => {
                    self.forget(|shot| files.contains(&shot.file));
                    let _ = self.shots.keep();
                }
                News::Thumb(file, picture) => {
                    let texture = picture.map(|picture| bake::texture(&self.ctx, "thumb", &picture));
                    self.wanted += 1;
                    self.thumbs.insert(file, (texture, self.wanted));
                    // More than can be seen at once, but not a thousand of them for good.
                    if self.thumbs.len() > 60
                        && let Some(oldest) = self.thumbs.iter().min_by_key(|(_, (_, wanted))| *wanted).map(|(file, _)| file.clone())
                    {
                        self.thumbs.remove(&oldest);
                    }
                }
                News::Loaded(file, wish, Some(picture)) => {
                    let app = self.shots.all.iter().find(|shot| shot.file == file).map(|shot| shot.app.clone()).unwrap_or_default();
                    let taken = Taken { picture: Arc::new(picture), at: platform::anchor().unwrap_or_default(), app, saved: Some(file), ..Default::default() };
                    self.grant(wish, taken);
                }
                News::Loaded(..) => self.say_bad("That file can’t be opened"),
                // Unless the page was left before a key was pressed.
                News::Pressed(job, which, _) if self.asking != Some((job, which)) => {}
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
                News::Again(wait) => {
                    self.catch_up();
                    self.read_later(wait * 2);
                }
                News::Broke => {
                    self.busy = None;
                    self.film_broke();
                    if self.asking.take().is_some() {
                        self.hear();
                    }
                    let _ = self.tell.send(News::Said(Err("Something went wrong".into())));
                }
                News::Leave(done) => {
                    // A shot that's being drawn on is kept as well.
                    self.make_room();
                    self.wind_up();
                    let _ = done.send(());
                }
                News::Said(Ok(words)) => {
                    self.sound(Sound::Copy);
                    self.say(words);
                }
                // The card may have gone by then.
                News::Said(Err(why)) if self.card.is_none() && self.cover.is_none() && !self.open => self.tell_wrong(why),
                News::Said(Err(why)) => self.say_bad(why),
            }
        }
    }

    /// Something went wrong while nothing of the app was open.
    fn tell_wrong(&mut self, why: String) {
        if self.resume.is_some() {
            self.come_back();
            self.say_bad(why);
        } else if self.open {
            self.say_bad(why);
        } else {
            self.sound(Sound::No);
            self.lay_card(Card::wrong(why));
        }
    }

    // ------------------------------------------------------------ what's wanted with a shot that's there

    /// From a button on the card or in the list.
    pub(crate) fn grant(&mut self, wish: card::Wish, taken: Taken) {
        use card::Wish;
        let prefs = self.prefs.clone();
        let at = self.now();
        if taken.reel.is_some() {
            if wish == Wish::Link {
                self.make_link(taken, How::Asked);
            } else if let Some(file) = taken.saved {
                self.grant_film(wish, &file);
            }
            return;
        }
        match wish {
            Wish::Play | Wish::Bin | Wish::Cut => {}
            Wish::Link => self.make_link(taken, How::Asked),
            Wish::Draw => self.draw_on(taken),
            Wish::Copy => self.aside(move |machine| {
                let how = machine.copy_picture(&taken.picture, !prefs.to_clips).map(|()| "Copied");
                News::Recopied(taken.picture, machine.copies(), how)
            }),
            Wish::Pin => {
                self.machine.pin((*taken.picture).clone(), taken.at, pin_look(&prefs));
                self.sound(Sound::Pin);
                self.say("Pinned");
            }
            Wish::Words => self.aside(move |machine| {
                News::Said(machine.read(&taken.picture).and_then(|lines| if lines.is_empty() { Err("No text there".into()) } else { machine.copy_words(&lines.join(if prefs.join { " " } else { "\n" }), !prefs.to_clips).map(|()| "Text copied") }))
            }),
            Wish::Save => {
                if prefs.naming == names::Naming::Number {
                    self.prefs.number = self.prefs.number.wrapping_add(1).max(1);
                    self.keep_prefs();
                }
                self.aside_with(self.saving.clone(), move |machine| match save(machine, &prefs, &taken, false, at) {
                    Ok(shot) => {
                        let taken = Taken { saved: shot.as_ref().map(|shot| shot.file.clone()), ..taken };
                        News::Carried(taken, Done { shot, ..Default::default() }, false)
                    }
                    Err(why) => News::Said(Err(why)),
                });
            }
        }
    }

    /// The same for one from the list, which has to be opened first. What it's for matters: drawing changes what's in it.
    fn grant_shot(&mut self, wish: card::Wish, shot: &Shot) {
        if shot.is_film() && wish != card::Wish::Link {
            return self.grant_film(wish, &shot.file);
        }
        if wish == card::Wish::Link {
            // The file is sent as it is.
            let reel = shot.is_film().then_some((shot.long, 0));
            return self.make_link(Taken { saved: Some(shot.file.clone()), reel, ..Default::default() }, How::Asked);
        }
        let file = shot.file.clone();
        self.aside(move |_| {
            let picture = image::open(&file).ok().map(|picture| picture.to_rgba8());
            News::Loaded(file, wish, picture)
        });
    }

    /// Small pictures for the list, made on the side and only once while they're looked at.
    pub(crate) fn thumb(&mut self, file: &Path) -> Option<TextureHandle> {
        self.wanted += 1;
        if let Some((there, wanted)) = self.thumbs.get_mut(file) {
            *wanted = self.wanted;
            return there.clone();
        }
        self.thumbs.insert(file.to_owned(), (None, self.wanted));
        let file = file.to_owned();
        self.aside(move |_| {
            let _turn = Turn::take();
            let small = image::open(&file).ok().map(|picture| {
                let part = (440.0 / picture.width() as f32).max(280.0 / picture.height() as f32).min(1.0);
                let less = |many: u32| ((many as f32 * part) as u32).clamp(1, 2048);
                picture.thumbnail_exact(less(picture.width()), less(picture.height())).into_rgba8()
            });
            News::Thumb(file, small)
        });
        None
    }

    /// The window has closed. Only the ones the popup shows stay, as it opens in a moment and the window rarely does.
    fn fewer_thumbs(&mut self) {
        let near: Vec<&Path> = self.shots.all.iter().filter(|shot| !shot.gone).take(popup_page::in_popup()).map(|shot| shot.still.as_deref().unwrap_or(&shot.file)).collect();
        self.thumbs.retain(|file, _| near.contains(&file.as_path()));
    }

    /// What may have changed while nothing was open. The files on the side, as a drive that's asleep or far away takes its time to answer.
    fn look_outside(&mut self) {
        self.catch_up();
        self.along = self.machine.starts_along();
        // What couldn't be opened gets another chance.
        self.thumbs.retain(|_, (picture, _)| picture.is_some());
        // Those that were only here for their link go once it has ended.
        self.forget(|shot| shot.gone);
        let files: Vec<PathBuf> = self.shots.all.iter().filter(|shot| !shot.gone).map(|shot| shot.file.clone()).collect();
        if !files.is_empty() {
            self.aside(move |_| News::Gone(snap::shots::gone(files, |file| file.exists())));
        }
    }

    // ------------------------------------------------------------ what comes in from outside

    /// Whether the card that asks about new versions is there this time.
    fn asks_again(&self) {
        notice::opened(&self.ctx, &self.updates, (!cfg!(test)).then(platform::room));
    }

    /// How much higher the window is for it.
    fn extra(&self) -> f32 {
        if self.page == Page::Main { notice::extra(&self.ctx, self.whole().y - 2.0 * ROOM) } else { 0.0 }
    }

    fn take_events(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            // The wheel leads to the settings as the menu does, without showing that.
            let wheel = event == Event::Middle;
            if wheel && self.panel.is_some() {
                continue;
            }
            let event = if wheel { Event::Opened { menu: true } } else { event };
            match event {
                Event::Opened { menu } => {
                    motion::settle(self.prefs.still);
                    self.make_room();
                    if !menu && self.film.is_some() {
                        // The icon is what stops it now.
                        self.put_away();
                        self.window.hide();
                        self.leaving = false;
                        self.end_film();
                        self.film_again();
                        continue;
                    }
                    self.page = if menu { Page::Menu } else { Page::Main };
                    // If it closed with a button held down, nobody heard it being let go.
                    self.ctx.input_mut(|i| i.pointer = Default::default());
                    (self.hushed, self.unseen, self.open, self.toast) = (false, true, true, None);
                    (self.opened, self.had_focus, self.size) = (Instant::now(), false, Vec2::ZERO);
                    self.leaving = false;
                    self.look_outside();
                    self.asks_again();
                    // Written down once it has closed: saving takes a moment, and the popup would come that much later.
                    let here = platform::anchor();
                    self.elsewhere |= self.prefs.anchor != here;
                    self.prefs.anchor = here;
                    if !menu {
                        match self.prefs.icon_click {
                            snap::prefs::IconClick::Popup => {}
                            // It's on its way already, and there's nothing else to see.
                            snap::prefs::IconClick::Area if self.busy.is_some() => {
                                self.put_away();
                                self.window.hide();
                            }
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
                    self.put_away();
                    self.leaving = false;
                    self.window.hide();
                    self.next_card();
                }
                Event::Beside if self.open && self.panel.is_none() && self.cover.is_none() && self.card.is_none() => self.close(),
                // Windows drops a hook that answered too late once, and right after waking up everything is late.
                Event::Back if self.asking.is_none() => self.hear(),
                Event::Shown | Event::Beside | Event::Middle | Event::Due | Event::Locked | Event::Back => {}
            }
            if wheel {
                self.open_window(window::Section::Capture);
            }
        }
        self.take_news();
    }

    /// The icon was clicked, and the popup comes in place of whatever was there. A shot that nobody has decided about isn't lost.
    fn make_room(&mut self) {
        self.window.stay();
        self.resume = None;
        // The menu was asked for while they were open. The window has made way for it already.
        if self.panel.take().is_some() {
            self.fewer_thumbs();
            if self.asking.take().is_some() {
                self.hear();
            }
        }
        self.held.extend(self.card.take().filter(Card::waits));
        if let Some(cover) = self.cover.take() {
            self.busy = None;
            if let Some(taken) = cover.taken.filter(|taken| taken.saved.is_none()) {
                self.carry(taken);
            }
        }
    }

    /// Settings and shots that couldn't be read when Snap was started, as something else had them open. Until they can be, nothing is
    /// saved over them. What was changed in the meantime stays.
    fn catch_up(&mut self) {
        self.shots.catch_up();
        let file = self.folder.join("settings.json");
        if self.unread
            && snap::disk::opens(&file)
            && let Ok(old) = Prefs::load(&file)
        {
            (self.prefs, self.unread) = (self.prefs.over(old), false);
            platform::set_anchor(self.prefs.anchor);
            self.hear();
        }
    }

    /// Looks again after a while, and then after a longer one, for some minutes.
    fn read_later(&mut self, wait: Duration) {
        if (self.unread || !self.shots.catch_up()) && wait < Duration::from_secs(600) {
            self.aside(move |_| {
                std::thread::sleep(wait);
                News::Again(wait)
            });
        }
    }

    fn keep_prefs(&mut self) {
        // A new version that's starting has the files to itself.
        if platform::is_aside() {
            return;
        }
        self.catch_up();
        if self.unread {
            return self.say_bad("Not saved. Your settings can’t be opened right now");
        }
        self.elsewhere = false;
        if let Err(why) = self.prefs.save(&self.folder.join("settings.json")) {
            self.say_bad(format!("Not saved. {why}"));
        }
    }

    fn say(&mut self, words: impl Into<String>) {
        self.toast = Some(Toast { words: words.into(), bad: false, since: Instant::now() });
    }

    fn sound(&self, sound: Sound) {
        if self.prefs.sounds > 0 {
            self.play(sound, self.prefs.sounds);
        }
    }

    /// Has a switch of its own.
    fn shutter(&self) {
        if self.prefs.shutter {
            self.play(Sound::Shot, self.prefs.loud);
        }
    }

    fn play(&self, sound: Sound, loud: u8) {
        sound.play(loud.min(100));
        #[cfg(test)]
        self.sounded.borrow_mut().push(sound);
    }

    fn say_bad(&mut self, words: impl Into<String>) {
        self.sound(Sound::No);
        self.toast = Some(Toast { words: words.into(), bad: true, since: Instant::now() });
    }

    // ------------------------------------------------------------ a frame

    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        notice::drawn(&ctx);
        pull::begin(&ctx, popup_page::WIDEST);
        if !self.is_pulled() {
            pull::plain();
        }
        self.watch_film(&ctx);
        if self.cover.is_some() {
            return self.draw_cover(ui);
        }
        if self.card.is_some() {
            return self.draw_card(ui);
        }
        if self.film.is_some() && !self.open && !self.leaving {
            return self.draw_film(ui);
        }
        if self.panel.is_some() {
            self.draw_window(ui);
            if self.panel.is_some() {
                let size = (self.window_size(&ctx) * ctx.pixels_per_point()).round();
                self.window.centre((size.x as i32, size.y as i32));
            }
            return;
        }
        // It goes a little faster than it came.
        let left_over = if self.leaving { motion::run(&ctx, closing(), motion::QUICK).map_or(0.0, |gone| 1.0 - motion::ease(gone / motion::QUICK)) } else { 1.0 };
        if left_over == 0.0 {
            self.leaving = false;
            self.window.hide();
            return self.next_card();
        }
        let whole = self.whole();
        let extra = self.extra();
        let window = whole + vec2(0.0, extra);
        let all = Rect::from_min_size(pull::corner(&ctx, window).unwrap_or(pos2(menu::across(&ctx, whole.x), 0.0)), window).shrink(ROOM);
        let sheet = notice::beside(&ctx, all, extra);
        let asks = notice::card_at(&ctx, all);
        // Before the input is looked at, as this may ask the context something too.
        let pulls = self.limits().is_some();
        let (focused, escape, beside) = ctx.input(|i| {
            let beside = i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|at| !sheet.contains(at) && !(self.page == Page::Main && (notice::on_badge(&self.updates, sheet, at) || pulls && pull::holds(i, sheet, at))) && !asks.is_some_and(|card| card.contains(at)));
            (i.viewport().focused == Some(true), i.key_pressed(Key::Escape), beside)
        });
        let left = !focused && self.had_focus && self.opened.elapsed() > Duration::from_millis(250);
        if focused && !self.had_focus {
            self.had_focus = true;
            platform::has_focus();
        }
        let back = escape && self.page == Page::News;
        if back {
            self.page = Page::Main;
        }
        let gone = self.open && (escape && !back || beside || left);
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
            let up = vec2(0.0, motion::near(ui.ctx(), 8.0 * (1.0 - open) + 4.0 * (1.0 - left_over)));
            let (sheet, all) = (sheet.translate(up), all.translate(up));
            ui.multiply_opacity(open * left_over);
            look::sheet(ui.painter(), sheet);
            // Another page of the popup comes in while its box is already there.
            let mut page = part(ui, ui.max_rect());
            page.multiply_opacity(flip);
            let whole = std::mem::replace(ui, page);
            let page = self.page;
            match page {
                Page::Menu => self.menu(ui, sheet),
                Page::Main => {
                    self.main(ui, sheet);
                    if notice::badge(ui, sheet, &self.updates) {
                        self.page = Page::News;
                    }
                }
                Page::News => {
                    if !notice::page(ui, sheet, &self.updates, NAME, mark) {
                        self.page = Page::Main;
                    }
                }
            }
            *ui = whole;
            self.draw_toast(ui, sheet);
            if page == Page::Main && self.page == Page::Main && self.panel.is_none()
                && let Some(limits) = self.limits()
            {
                pull::edges(ui, sheet, limits, |at| notice::on_badge(&self.updates, sheet, at));
            }
            if page == Page::Main && self.page == Page::Main && self.open && self.panel.is_none() && self.cover.is_none()
                && let Some(answer) = notice::ask(ui, all, NAME, mark)
            {
                self.updates.answer(answer);
            }
        });
        if self.panel.is_some() || self.cover.is_some() || !self.open {
            // It's another window from the next frame on, or none.
            return;
        }
        let size = ((self.whole() + vec2(0.0, self.extra())) * ctx.pixels_per_point()).round();
        if size != self.size {
            self.size = size;
            ctx.request_repaint();
        }
        if !self.hushed {
            pull::place(self.window, (size.x as i32, size.y as i32));
        }
    }

    /// How big the settings are. On a low screen they're as high as fits there, or their lower end couldn't be reached.
    fn window_size(&self, ctx: &egui::Context) -> Vec2 {
        let dot = ctx.pixels_per_point();
        (self.room)(self.window).map_or(WINDOW, |(wide, high)| WINDOW.min(vec2(wide as f32, high as f32) / dot))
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

    /// The bar and Alt + F4 can ask any window to close. That's for the window: Snap goes on, or the keys would do nothing any more.
    fn asked_to_close(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        if self.cover.is_some() {
            // Escape is for that.
        } else if self.card.is_some() {
            self.put_card_away();
        } else if self.panel.is_some() || self.open {
            self.close();
        }
    }

    fn close(&mut self) {
        pull::let_go();
        self.put_away();
        if self.panel.take().is_some() {
            self.window.gather();
            self.page = Page::Main;
            self.fewer_thumbs();
            if self.asking.take().is_some() {
                self.hear();
            }
            self.next_card();
        } else if motion::calm() || self.unseen {
            self.window.hide();
            self.next_card();
        } else {
            // Whoever types on right away shouldn't have to wait for that.
            self.window.give_back();
            self.leaving = true;
            motion::begin(&self.ctx, closing());
        }
    }

    /// Whether a new version can take over: not in the middle of a shot, a recording or an upload, and not while something that would be
    /// gone afterwards is on the screen.
    fn is_free(&self) -> bool {
        let shows = self.cutting.is_some() || self.cover.is_some() || self.card.is_some() || self.film.is_some() || !self.held.is_empty() || self.machine.has_pins();
        !shows && self.busy.is_none_or(|since| since.elapsed() > Duration::from_secs(15)) && self.sending.is_empty() && self.asking.is_none() && Arc::strong_count(&self.saving) == 1
    }

    /// Two copies can't have the same keys, so the new version gets them before it asks. If it didn't start, they're taken again.
    fn lend_keys(&mut self) {
        let starts = self.updates.stage() == renew::Stage::Starting;
        if starts != self.without_keys {
            self.without_keys = starts;
            if starts {
                self.machine.hear(Vec::new(), false, Arc::new(|_| {}));
            } else {
                self.hear();
            }
        }
    }

    fn put_away(&mut self) {
        (self.had_focus, self.open) = (false, false);
        self.updates.seen();
    }

    fn open_window(&mut self, section: window::Section) {
        self.panel = Some(window::Panel::at(section));
        (self.page, self.open, self.toast) = (Page::Main, true, None);
        self.look_outside();
        self.window.spread();
        self.size = Vec2::ZERO;
        self.ctx.request_repaint();
    }

    fn flip_along(&mut self) {
        if let Err(why) = self.machine.start_along(!self.along) {
            self.say_bad(if popup::store::from_store() { &why } else { popup::here("Windows refused that", "That didn’t work") });
        }
        self.along = self.machine.starts_along();
    }

    /// Lets a shot that's being saved get to the disk, unless that takes forever.
    fn finish(&mut self) {
        if let Some(stop) = &self.cutting {
            // The whole one is still there.
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        let since = Instant::now();
        // A long recording has more to write down.
        let most = Duration::from_secs(if self.film.is_some() { 60 } else { 10 });
        // What comes in may have to be saved in its turn.
        while Arc::strong_count(&self.saving) > 1 && since.elapsed() < most {
            std::thread::sleep(Duration::from_millis(5));
            self.take_news();
        }
        self.take_news();
    }

    fn quit(&mut self) {
        self.wind_up();
        #[cfg(test)]
        if tests::STAYS.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        platform::leave()
    }

    /// Everything that would be lost if it stopped right now gets to the disk.
    fn wind_up(&mut self) {
        self.window.hide();
        if self.elsewhere && !self.unread {
            self.keep_prefs();
        }
        self.finish_film();
        self.finish();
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
    let usual = || names::free(&folder, &name, ending, |path| path.exists());
    let mut asked = None;
    if ask {
        asked = machine.ask_file(&usual());
        if asked.is_none() {
            return Ok(None);
        }
    }
    // One after the other: two in the same second would find the same name free.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|broken| broken.into_inner());
    let is = |file: &Path, all: &[&str]| file.extension().is_some_and(|now| all.iter().any(|one| now.eq_ignore_ascii_case(one)));
    let file = match asked {
        None => usual(),
        Some(chosen) if is(&chosen, &[ending]) => chosen,
        // It becomes another file than the one that Windows has asked about.
        Some(chosen) => {
            let name = if is(&chosen, &["png", "jpg", "jpeg"]) { chosen.file_stem() } else { chosen.file_name() }.unwrap_or_default().to_string_lossy().into_owned();
            names::free(chosen.parent().unwrap_or(&folder), &name, ending, |path| path.exists())
        }
    };
    snap::disk::write(&file, &bytes)?;
    Ok(Some(Shot { file, at, wide, high, app: taken.app.clone(), ..Default::default() }))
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
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.asked_to_close(ctx);
        // A new version is taking over, and whatever comes in is for that one.
        if platform::is_aside() {
            return;
        }
        self.take_events();
        notice::tend(&self.updates, NAME, self.is_free(), true);
        self.lend_keys();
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

/// The same, for what goes in steps: a touchpad sends many small bits of a notch, and only a whole one counts.
fn whole_notches(ctx: &egui::Context) -> i32 {
    let more = notches(ctx);
    if more == 0.0 {
        return 0;
    }
    let id = egui::Id::new("bits of a notch");
    ctx.data_mut(|data| {
        let kept: f32 = data.get_temp(id).unwrap_or_default();
        // Turning back starts again.
        let sum = more + if kept * more < 0.0 { 0.0 } else { kept };
        let whole = (sum + 0.001 * sum.signum()).trunc();
        data.insert_temp(id, sum - whole);
        whole as i32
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
