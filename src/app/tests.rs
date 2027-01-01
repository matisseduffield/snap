//! The app without a window: frames are run by hand on a made-up PC, and what's drawn is read back.

use super::*;
use bake::Paper;
use eframe::egui::{Event as E, Modifiers, RawInput, Shape};
use machine::{Did, MadeUp};
use snap::{marks::Tool, prefs::{CardClick, IconClick, Way}};
use renew::Stage;
use window::Section;

mod faults;
mod films;
mod hunt;
mod links;
mod monkey;

/// Quit is pressed as well by someone who presses anything, and would end the tests themselves.
pub static STAYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub struct Screen {
    pub ctx: egui::Context,
    pub app: App,
    pub pc: Arc<MadeUp>,
    tell: mpsc::Sender<Event>,
    time: f64,
    pub at: Pos2,
    pub held: Modifiers,
    pub texts: Vec<(String, Rect)>,
    pub paper: Paper,
    delay: Duration,
    folder: PathBuf,
}

impl Screen {
    pub fn new(scale: f32) -> Self {
        Self::on(MadeUp::default(), scale)
    }

    pub fn on(pc: MadeUp, scale: f32) -> Self {
        static MANY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        Self::at(pc, scale, std::env::temp_dir().join(format!("snap-app-{}-{}", std::process::id(), MANY.fetch_add(1, std::sync::atomic::Ordering::Relaxed))))
    }

    /// With what's in this folder already.
    pub fn at(pc: MadeUp, scale: f32, folder: PathBuf) -> Self {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(scale);
        look::style(&ctx);
        ctx.options_mut(|o| o.warn_on_id_clash = true);
        let (tell, events) = mpsc::channel();
        let window = Window::of(&eframe::CreationContext::_new_kittest(ctx.clone()));
        let pc = Arc::new(pc);
        let mut app = App::with(ctx.clone(), window, folder.clone(), pc.clone(), events);
        app.frozen = Some(1_798_403_730);
        app.prefs.jpg_over = 0;
        Self { ctx, app, pc, tell, time: 0.0, at: Pos2::ZERO, held: Modifiers::NONE, texts: Vec::new(), paper: Paper::default(), delay: Duration::MAX, folder }
    }

    pub fn open(&mut self, menu: bool) {
        self.tell.send(Event::Opened { menu }).unwrap();
        self.frame(Vec::new());
        self.tell.send(Event::Shown).unwrap();
        self.settle();
    }

    /// Gives what's done on the side the time for it.
    pub fn settle(&mut self) {
        for _ in 0..12 {
            self.wait(0.05);
            std::thread::sleep(Duration::from_millis(4));
        }
    }

    pub fn until(&mut self, done: impl Fn(&App) -> bool) {
        // By the clock: what's done on the side can take long on a slow PC.
        let since = Instant::now();
        while since.elapsed() < Duration::from_secs(60) {
            self.frame(Vec::new());
            if done(&self.app) {
                return self.settle();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("it never came to that: {:?}", self.words());
    }

    pub fn window(&mut self, section: Section) {
        self.app.open_window(section);
        self.settle();
    }

    /// A key that works everywhere.
    pub fn shoot(&mut self, job: Job) {
        self.app.start(job, false);
        self.until(|app| app.busy.is_none() || app.cover.is_some());
        self.at = pos2(self.pc.grab.pointer.0 as f32, self.pc.grab.pointer.1 as f32);
        self.point(self.at);
    }

    pub fn size(&self) -> Vec2 {
        match () {
            () if self.app.cover.is_some() => vec2(self.pc.grab.picture.width() as f32, self.pc.grab.picture.height() as f32) / self.ctx.pixels_per_point(),
            () if self.app.card.is_some() => self.app.card_size(),
            () if self.app.panel.is_some() => self.app.window_size(&self.ctx),
            () if self.app.film.is_some() && !self.app.open => self.app.film_room(),
            () => self.app.whole() + vec2(0.0, self.app.extra()),
        }
    }

    pub fn wait(&mut self, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            self.frame(Vec::new());
        }
    }

    pub fn frame(&mut self, mut events: Vec<E>) {
        if self.ctx.input(|i| i.modifiers) != self.held {
            events.insert(0, E::ModifiersChanged(self.held));
        }
        self.time += 1.0 / 60.0;
        let mut input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size())), time: Some(self.time), events, focused: true, ..Default::default() };
        input.viewports.entry(input.viewport_id).or_default().focused = Some(true);
        self.app.take_events();
        let out = self.ctx.clone().run_ui(input, |ui| self.app.draw(ui));
        self.delay = out.viewport_output.values().map(|v| v.repaint_delay).min().unwrap_or(Duration::MAX);
        self.texts.clear();
        fn read(shape: &Shape, clip: Rect, texts: &mut Vec<(String, Rect)>) {
            match shape {
                Shape::Vec(all) => all.iter().for_each(|s| read(s, clip, texts)),
                Shape::Text(t) if !t.galley.text().is_empty() && t.opacity_factor > 0.05 && clip.intersects(t.visual_bounding_rect()) => texts.push((t.galley.text().to_owned(), t.visual_bounding_rect())),
                _ => {}
            }
        }
        for shape in &out.shapes {
            read(&shape.shape, shape.clip_rect, &mut self.texts);
        }
        self.paper.take(out.textures_delta, out.shapes);
        assert!(!self.texts.iter().any(|(t, _)| t.contains('🔥') || t.contains("use of")), "two things share an id: {:?}", self.words());
    }

    pub fn point(&mut self, at: Pos2) {
        self.at = at;
        self.frame(vec![E::PointerMoved(at)]);
        self.wait(0.2);
    }

    pub fn button(&mut self, button: PointerButton, pressed: bool) {
        self.frame(vec![E::PointerMoved(self.at), E::PointerButton { pos: self.at, button, pressed, modifiers: self.held }]);
    }

    pub fn click(&mut self, at: Pos2) {
        self.point(at);
        self.button(PointerButton::Primary, true);
        self.button(PointerButton::Primary, false);
        self.settle();
    }

    /// Everything of a drag but letting go.
    pub fn pull(&mut self, from: Pos2, to: Pos2) {
        self.point(from);
        self.button(PointerButton::Primary, true);
        for part in 1..=8 {
            self.at = from.lerp(to, part as f32 / 8.0);
            self.frame(vec![E::PointerMoved(self.at)]);
        }
        self.wait(0.3);
    }

    pub fn drag(&mut self, from: Pos2, to: Pos2) {
        self.pull(from, to);
        self.button(PointerButton::Primary, false);
        self.settle();
    }

    /// The last one that says so: a page is drawn after the sidebar.
    pub fn place(&self, words: &str) -> Pos2 {
        self.texts.iter().rfind(|(t, _)| t == words).unwrap_or_else(|| panic!("{words} isn't in {:?}", self.words())).1.center()
    }

    pub fn press(&mut self, words: &str) {
        self.click(self.place(words));
    }

    pub fn key(&mut self, key: Key) {
        for pressed in [true, false] {
            self.frame(vec![E::Key { key, physical_key: None, pressed, repeat: false, modifiers: self.held }]);
        }
        self.settle();
    }

    pub fn write(&mut self, words: &str) {
        self.frame(vec![E::Text(words.into())]);
        self.wait(0.1);
    }

    pub fn words(&self) -> Vec<&str> {
        self.texts.iter().map(|(t, _)| t.as_str()).collect()
    }

    pub fn has(&self, words: &str) -> bool {
        self.words().contains(&words)
    }

    /// The picture that was saved last.
    pub fn saved(&self) -> RgbaImage {
        image::open(&self.app.shots.all[0].file).unwrap().to_rgba8()
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
        let _ = std::fs::remove_dir_all(&self.pc.folder);
    }
}

/// Makes a file that's there impossible to read, until what comes back is called.
fn hold(file: &Path) -> impl FnOnce() + use<> {
    let (file, aside) = (file.to_owned(), file.with_extension("held"));
    std::fs::rename(&file, &aside).unwrap();
    std::fs::create_dir(&file).unwrap();
    move || {
        std::fs::remove_dir(&file).unwrap();
        std::fs::rename(&aside, &file).unwrap();
    }
}

fn screen(change: impl FnOnce(&mut Prefs)) -> Screen {
    let mut screen = Screen::new(1.0);
    change(&mut screen.app.prefs);
    screen
}

#[test]
fn an_area_is_copied_and_saved_the_moment_it_is_let_go() {
    let mut screen = screen(|_| {});
    screen.shoot(Job::Area);
    assert!(screen.app.cover.is_some());
    screen.drag(pos2(200.0, 200.0), pos2(500.0, 380.0));
    screen.until(|app| app.card.is_some());
    assert!(screen.app.cover.is_none() && screen.pc.take().contains(&Did::Copied(301, 181)));
    assert_eq!(screen.saved().dimensions(), (301, 181));
    assert!(screen.has("Copied, Saved"), "{:?}", screen.words());
}

#[test]
fn a_click_takes_the_window_below_it() {
    let mut screen = screen(|_| {});
    screen.shoot(Job::Area);
    screen.click(pos2(600.0, 100.0));
    screen.until(|app| app.card.is_some());
    assert!(screen.pc.take().contains(&Did::Copied(960, 520)));
}

#[test]
fn each_way_does_only_what_it_says() {
    for (way, copied, saved) in [(Way::Copy, true, false), (Way::Save, false, true), (Way::Both, true, true), (Way::Ask, false, false)] {
        let mut screen = screen(|prefs| prefs.tasks = way.tasks());
        screen.shoot(Job::Screen);
        screen.until(|app| app.card.is_some());
        assert_eq!(screen.pc.take().contains(&Did::Copied(1280, 720)), copied, "{way:?}");
        assert_eq!(screen.app.shots.all.len(), usize::from(saved), "{way:?}");
        // Asked, it waits for as long as it takes.
        screen.wait(6.0);
        assert_eq!(screen.app.card.is_some(), way == Way::Ask);
    }
}

#[test]
fn asked_what_to_do_it_does_that() {
    let mut screen = screen(|prefs| prefs.tasks = Way::Ask.tasks());
    screen.shoot(Job::Screen);
    screen.until(|app| app.card.is_some());
    screen.press("Copy");
    assert!(screen.pc.take().contains(&Did::Copied(1280, 720)) && screen.app.shots.all.is_empty());
    let mut screen = self::screen(|prefs| prefs.tasks = Way::Ask.tasks());
    screen.shoot(Job::Screen);
    screen.until(|app| app.card.is_some());
    screen.press("Save");
    screen.until(|app| app.shots.all.len() == 1);
}

#[test]
fn without_a_card_nothing_is_seen_after_a_shot() {
    let mut screen = screen(|prefs| prefs.tasks = vec![Task::Copy]);
    screen.app.start(Job::Screen, false);
    screen.settle();
    screen.settle();
    assert!(screen.app.card.is_none() && screen.pc.take().contains(&Did::Copied(1280, 720)));
}

#[test]
fn escape_and_the_other_button_take_nothing() {
    for other in [false, true] {
        let mut screen = screen(|_| {});
        screen.shoot(Job::Area);
        screen.pc.take();
        if other {
            screen.button(PointerButton::Secondary, true);
            screen.button(PointerButton::Secondary, false);
        } else {
            screen.key(Key::Escape);
        }
        assert!(screen.app.cover.is_none() && screen.app.card.is_none() && screen.pc.take().is_empty());
        // And the next one can be taken.
        screen.shoot(Job::Area);
        assert!(screen.app.cover.is_some());
    }
}

#[test]
fn what_is_drawn_first_is_on_the_shot() {
    let mut screen = screen(|_| {});
    screen.shoot(Job::Area);
    screen.key(Key::R);
    screen.drag(pos2(300.0, 250.0), pos2(400.0, 330.0));
    assert_eq!(screen.app.cover.as_ref().unwrap().marks().len(), 1);
    screen.key(Key::Tab);
    screen.drag(pos2(250.0, 200.0), pos2(500.0, 400.0));
    screen.until(|app| app.card.is_some());
    let saved = screen.saved();
    assert_eq!(saved.dimensions(), (251, 201));
    let edge = saved.get_pixel(100, 50);
    assert!(edge[0] > 200 && edge[1] < 120, "{edge:?}");
    assert_eq!(saved.get_pixel(100, 90)[2], 252);
}

#[test]
fn drawing_can_be_moved_undone_and_taken_away() {
    let mut screen = screen(|_| {});
    screen.shoot(Job::Area);
    let marks = |screen: &Screen| screen.app.cover.as_ref().unwrap().marks().to_vec();
    screen.key(Key::A);
    screen.drag(pos2(300.0, 250.0), pos2(400.0, 330.0));
    screen.drag(pos2(350.0, 290.0), pos2(370.0, 290.0));
    assert_eq!((marks(&screen).len(), marks(&screen)[0].from), (1, pos2(320.0, 250.0)));
    screen.held = Modifiers::CTRL;
    screen.key(Key::Z);
    assert_eq!(marks(&screen)[0].from, pos2(300.0, 250.0));
    // With Ctrl it's a new one on top of the other.
    screen.drag(pos2(350.0, 290.0), pos2(420.0, 290.0));
    assert_eq!(marks(&screen).len(), 2);
    screen.key(Key::Z);
    screen.key(Key::Z);
    assert!(marks(&screen).is_empty());
    screen.key(Key::Y);
    assert_eq!(marks(&screen).len(), 1);
    screen.held = Modifiers::NONE;
    // A click with the other button on it takes it away, and beside it closes.
    screen.point(pos2(350.0, 290.0));
    screen.button(PointerButton::Secondary, true);
    screen.button(PointerButton::Secondary, false);
    assert!(marks(&screen).is_empty() && screen.app.cover.is_some());
}

#[test]
fn letters_go_into_the_text_and_not_to_the_tools() {
    let mut screen = screen(|_| {});
    screen.shoot(Job::Area);
    screen.key(Key::T);
    screen.click(pos2(300.0, 300.0));
    screen.write("Era");
    for key in [Key::E, Key::R, Key::A] {
        screen.key(key);
    }
    screen.key(Key::Enter);
    let cover = screen.app.cover.as_ref().unwrap();
    assert_eq!((cover.marks()[0].words.as_str(), cover.tool()), ("Era", Tool::Text));
    // Nothing written, nothing there.
    screen.click(pos2(700.0, 500.0));
    screen.key(Key::Escape);
    assert_eq!(screen.app.cover.as_ref().unwrap().marks().len(), 1);
}

#[test]
fn an_area_can_wait_for_enter() {
    let mut screen = screen(|prefs| prefs.quick = false);
    screen.shoot(Job::Area);
    screen.drag(pos2(200.0, 200.0), pos2(400.0, 300.0));
    assert!(screen.app.cover.is_some() && screen.has("X: 200 Y: 200 W: 201 H: 101"), "{:?}", screen.words());
    // By its corner, and then all of it.
    screen.drag(pos2(400.0, 300.0), pos2(450.0, 340.0));
    screen.drag(pos2(300.0, 250.0), pos2(310.0, 260.0));
    assert!(screen.has("X: 210 Y: 210 W: 251 H: 141"), "{:?}", screen.words());
    screen.key(Key::Enter);
    screen.until(|app| app.card.is_some());
    assert_eq!(screen.app.prefs.last, Some(Box2::new(210, 210, 461, 351)));
    screen.app.start(Job::Again, false);
    screen.until(|app| app.shots.all.len() == 2);
    assert_eq!((screen.app.shots.all[0].wide, screen.app.shots.all[0].high), (251, 141));
}

#[test]
fn keys_and_numbers_do_what_they_do_in_sharex() {
    for key in [Key::Space, Key::Num1, Key::Backtick] {
        let mut screen = screen(|_| {});
        screen.shoot(Job::Area);
        screen.key(key);
        screen.until(|app| app.card.is_some());
        assert!(screen.pc.take().contains(&Did::Copied(1280, 720)), "{key:?}");
    }
    let mut screen = screen(|_| {});
    screen.shoot(Job::Area);
    screen.key(Key::ArrowRight);
    screen.held = Modifiers::SHIFT;
    screen.key(Key::ArrowUp);
    assert!(screen.pc.take().ends_with(&[Did::Moved(641, 360), Did::Moved(640, 350)]));
}

#[test]
fn text_and_colours_are_copied() {
    let mut screen = screen(|_| {});
    screen.shoot(Job::Words);
    screen.drag(pos2(200.0, 200.0), pos2(500.0, 380.0));
    screen.until(|app| app.card.is_some());
    assert!(screen.pc.take().contains(&Did::Words("Left lever first,\nthen the door.".into())) && screen.has("Text copied"));
    assert!(screen.app.shots.all.is_empty());
    let mut screen = self::screen(|_| {});
    screen.shoot(Job::Colour);
    screen.click(pos2(300.0, 300.0));
    assert!(screen.pc.take().contains(&Did::Words("#FAFAFC".into())) && screen.has("#FAFAFC"));
    // Kept out of Clips, if that's how it's set.
    let mut screen = self::screen(|prefs| prefs.to_clips = false);
    screen.shoot(Job::Colour);
    screen.click(pos2(300.0, 300.0));
    assert!(screen.pc.take().contains(&Did::Hushed));
}

#[test]
fn a_shot_can_be_drawn_on_before_anything_else_happens() {
    let mut screen = screen(|prefs| prefs.flip(Task::Draw));
    screen.shoot(Job::Area);
    screen.drag(pos2(200.0, 200.0), pos2(500.0, 400.0));
    screen.until(|app| app.cover.as_ref().is_some_and(|cover| cover.taken.is_some()));
    assert!(screen.app.shots.all.is_empty());
    screen.key(Key::R);
    screen.drag(pos2(600.0, 330.0), pos2(680.0, 390.0));
    screen.press("Done");
    screen.until(|app| app.card.is_some());
    let saved = screen.saved();
    assert_eq!(saved.dimensions(), (301, 201));
    assert!(saved.pixels().filter(|dot| dot[0] > 200 && dot[1] < 120).count() > 300);
}

#[test]
fn a_shot_closed_while_drawing_is_still_kept() {
    let mut screen = screen(|prefs| prefs.flip(Task::Draw));
    screen.shoot(Job::Screen);
    screen.until(|app| app.cover.is_some());
    screen.key(Key::Escape);
    screen.until(|app| app.card.is_some());
    assert_eq!(screen.app.shots.all.len(), 1);
}

#[test]
fn the_window_comes_back_after_a_shot() {
    let mut screen = screen(|_| {});
    screen.window(Section::Files);
    screen.shoot(Job::Area);
    assert!(screen.app.panel.is_none());
    screen.key(Key::Escape);
    assert_eq!(screen.app.panel.as_ref().unwrap().section, Section::Files);
}

#[test]
fn the_bar_has_every_tool_and_stays_on_the_screen() {
    let mut screen = screen(|_| {});
    screen.shoot(Job::Area);
    let bar = screen.app.bar_for_tests();
    assert!(bar.left() >= 0.0 && bar.right() <= 1280.0 && bar.top() == 0.0, "{bar:?}");
    for (at, tool) in Tool::AREAS.into_iter().chain(Tool::DRAWS).enumerate() {
        let place = screen.app.tool_for_tests(tool);
        screen.click(place);
        assert_eq!(screen.app.cover.as_ref().unwrap().tool(), tool, "{at}");
        assert!(screen.app.bar_for_tests().right() <= 1280.0, "{tool:?} {:?}", screen.app.bar_for_tests());
    }
    // Pressing something on the bar never draws below it.
    assert!(screen.app.cover.as_ref().unwrap().marks().is_empty());
}

#[test]
fn a_game_is_not_disturbed() {
    let mut pc = MadeUp::default();
    pc.grab.game = true;
    let mut screen = Screen::on(pc, 1.0);
    screen.app.start(Job::Screen, false);
    screen.until(|app| app.shots.all.len() == 1);
    assert!(screen.app.card.is_none());
}

#[test]
fn a_key_is_set_and_told_when_someone_else_has_it() {
    let mut pc = MadeUp::default();
    pc.taken = vec![Job::Screen];
    *pc.next.lock().unwrap() = Some(Combo { ctrl: true, ..Combo::just(0x4A) });
    let mut screen = Screen::on(pc, 1.0);
    screen.app.hear();
    screen.window(Section::Keys);
    assert!(screen.has("Another app has it"));
    let at = screen.texts.iter().filter(|(words, _)| words == "Set").map(|(_, rect)| rect.center()).next().unwrap();
    screen.click(at);
    assert_eq!(screen.app.prefs.keys_of(Job::Everything), [Combo { ctrl: true, ..Combo::just(0x4A) }]);
    assert!(screen.has("J") && screen.app.asking.is_none());
}

#[test]
fn print_screen_and_page_up_both_take_an_area_and_each_can_go() {
    let mut screen = screen(|_| {});
    screen.window(Section::Keys);
    assert!(screen.has("Print Screen") && screen.has("or"), "{:?}", screen.words());
    // The small cross takes away the second one, and the plus brings another.
    let row = screen.place("Area").y;
    screen.click(pos2(WINDOW.x - 24.0 - 23.0, row));
    assert_eq!(screen.app.prefs.keys_of(Job::Area), [Combo::just(snap::keys::PRINT)]);
    *screen.pc.next.lock().unwrap() = Some(Combo::just(0x78));
    let left = screen.texts.iter().find(|(words, _)| words == "Print Screen").unwrap().1.left();
    screen.click(pos2(left - 27.0, row));
    assert_eq!(screen.app.prefs.keys_of(Job::Area), [Combo::just(snap::keys::PRINT), Combo::just(0x78)]);
}

#[test]
fn every_settings_page_is_drawn_from_end_to_end() {
    let mut screen = screen(|_| {});
    for section in [Section::After, Section::Capture, Section::Record, Section::Link, Section::Files, Section::Keys, Section::General, Section::About, Section::Shots] {
        screen.window(section);
        screen.app.panel.as_mut().unwrap().scroll = 9999.0;
        screen.settle();
        assert!(screen.texts.iter().all(|(_, rect)| rect.right() <= WINDOW.x), "{section:?}");
    }
}

#[test]
fn choosing_where_shots_go_is_one_press_in_the_popup() {
    let mut screen = screen(|_| {});
    screen.open(false);
    screen.press("Clipboard");
    assert_eq!(screen.app.prefs.way(), Some(Way::Copy));
    screen.window(Section::After);
    screen.press("Pin it on top");
    assert!(screen.app.prefs.does(Task::Pin) && screen.app.prefs.way() == Some(Way::Copy));
}

#[test]
fn a_setting_is_found_by_other_words_and_changed_right_there() {
    let mut screen = screen(|prefs| prefs.lens_square = false);
    screen.window(Section::General);
    screen.write("crosshair");
    assert!(screen.has("Lines across the screen") && screen.has("Taking a shot") && !screen.has("Sounds"), "{:?}", screen.words());
    screen.press("Lines across the screen");
    assert!(screen.app.prefs.cross);
    screen.key(Key::Escape);
    screen.write("magnifier square");
    screen.press("Square magnifying glass");
    assert!(screen.app.prefs.lens_square);
    screen.write("nonsense");
    assert!(screen.has("Nothing like that"));
    screen.press("Files");
    assert!(screen.has("Named after") && screen.has("Find a setting"));
}

#[test]
fn every_setting_can_be_found_by_its_own_name() {
    let mut screen = screen(|_| {});
    screen.window(Section::After);
    for words in ["Show a small card", "Corner of the card", "How solid pins are", "Wait before a shot", "Cover Stash and Swap", "Fixed size", "Saved as", "Big ones become a JPG", "Pick a colour", "Take everything", "Sounds", "Reset settings"] {
        screen.write(words);
        screen.settle();
        assert!(screen.has(words), "{words}: {:?}", screen.words());
        screen.key(Key::Escape);
    }
}

#[test]
fn the_popup_leads_to_the_shots_and_the_settings() {
    for (back, section) in [(23.0, Section::Capture), (55.0, Section::Shots)] {
        let mut screen = screen(|_| {});
        screen.open(false);
        let right = popup::look::WIDTH + popup::look::ROOM;
        screen.click(pos2(right - back, screen.place("Snap").y));
        assert_eq!(screen.app.panel.as_ref().map(|panel| panel.section), Some(section));
    }
}

#[test]
fn help_is_there_for_the_first_shots_and_then_goes() {
    let mut screen = screen(|prefs| prefs.help = 1);
    screen.shoot(Job::Area);
    assert!(screen.has("an area") && screen.has("a window"), "{:?}", screen.words());
    screen.drag(pos2(200.0, 200.0), pos2(500.0, 380.0));
    screen.until(|app| app.card.is_some());
    screen.app.card = None;
    screen.shoot(Job::Area);
    assert!(!screen.has("an area") && screen.app.prefs.help == 0);
}

#[test]
fn the_bar_leads_to_all_settings_and_stays_put_while_an_area_waits() {
    let mut screen = screen(|prefs| prefs.quick = false);
    screen.shoot(Job::Area);
    let bar = screen.app.bar_for_tests();
    screen.drag(pos2(200.0, 200.0), pos2(500.0, 380.0));
    assert!(screen.has("Done") && screen.app.bar_for_tests() == bar);
    screen.click(screen.app.cell_for_tests("Options"));
    screen.press("All settings");
    assert!(screen.app.cover.is_none() && screen.app.panel.as_ref().is_some_and(|panel| panel.section == Section::Capture));
}

#[test]
fn shots_are_found_by_what_is_written_on_them_and_go_to_the_bin() {
    let mut screen = screen(|_| {});
    screen.shoot(Job::Screen);
    screen.until(|app| app.shots.all.first().is_some_and(|shot| !shot.words.is_empty()));
    screen.app.card = None;
    screen.window(Section::Shots);
    screen.write("lever");
    assert!(!screen.has("Nothing like that"));
    screen.write("s and more");
    assert!(screen.has("Nothing like that"));
    screen.key(Key::Escape);
    assert!(screen.app.panel.is_some() && !screen.has("Nothing like that"));
    let file = screen.app.shots.all[0].file.clone();
    let line = screen.place("now").y;
    let right = screen.place("now").x;
    screen.click(pos2(right + 54.0, line));
    assert!(screen.app.shots.all.is_empty() && screen.pc.take().contains(&Did::Binned(file)) && screen.has("Take one"), "{:?}", screen.words());
}

#[test]
fn the_card_does_what_the_settings_say() {
    let mut screen = screen(|prefs| prefs.card_click = CardClick::Folder);
    screen.shoot(Job::Screen);
    screen.until(|app| app.card.is_some());
    let file = screen.app.shots.all[0].file.clone();
    screen.click(pos2(120.0, 90.0));
    assert!(screen.pc.take().contains(&Did::Showed(file)) && screen.app.card.is_none());
}

#[test]
fn the_icon_can_take_a_shot_right_away() {
    let mut screen = screen(|prefs| prefs.icon_click = IconClick::Area);
    screen.tell.send(Event::Opened { menu: false }).unwrap();
    screen.until(|app| app.cover.is_some());
}

#[test]
fn a_click_beside_the_popup_closes_that_and_nothing_else() {
    let mut screen = screen(|_| {});
    let beside = |screen: &mut Screen| {
        screen.tell.send(Event::Beside).unwrap();
        screen.settle();
    };
    screen.open(false);
    assert!(screen.app.open);
    beside(&mut screen);
    assert!(!screen.app.open);
    screen.window(Section::Files);
    beside(&mut screen);
    assert!(screen.app.panel.is_some(), "the settings stay");
    screen.app.close();
    screen.app.start(Job::Area, false);
    screen.until(|app| app.cover.is_some());
    beside(&mut screen);
    assert!(screen.app.cover.is_some(), "so does an area that's being chosen");
}

/// It sends many small bits of a notch, and each was a whole step.
#[test]
fn a_touchpad_turns_the_magnifier_no_faster_than_a_mouse() {
    let mut screen = screen(|_| {});
    screen.app.start(Job::Area, false);
    screen.until(|app| app.cover.is_some());
    screen.point(pos2(200.0, 200.0));
    let turn = |screen: &mut Screen, notches: f32| {
        screen.frame(vec![E::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, notches), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Modifiers::NONE }]);
        screen.app.prefs.lens_dots
    };
    let first = screen.app.prefs.lens_dots;
    assert_eq!(turn(&mut screen, 1.0), first - 2);
    assert_eq!(turn(&mut screen, -1.0), first);
    for _ in 0..9 {
        assert_eq!(turn(&mut screen, 0.1), first);
    }
    assert_eq!(turn(&mut screen, 0.1), first - 2);
    // Turning back starts again.
    turn(&mut screen, 0.9);
    assert_eq!(turn(&mut screen, -0.5), first - 2);
    assert_eq!(turn(&mut screen, -0.5), first);
}

#[test]
fn the_popup_fades_away_and_a_key_does_not_wait_for_that() {
    let mut screen = screen(|_| {});
    screen.open(false);
    screen.frame(vec![E::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    screen.wait(0.05);
    assert!(!screen.app.open && screen.app.leaving, "still on its way");
    screen.wait(0.3);
    assert!(!screen.app.leaving);
    // Opened again halfway it stays.
    screen.open(false);
    screen.app.close();
    screen.frame(Vec::new());
    screen.open(false);
    screen.wait(0.5);
    assert!(screen.app.open && !screen.app.leaving);
    screen.app.close();
    screen.frame(Vec::new());
    screen.shoot(Job::Area);
    assert!(screen.app.cover.is_some() && !screen.app.leaving);
}

#[test]
fn sounds_are_off_until_they_are_switched_on_and_as_loud_as_asked() {
    let mut screen = screen(|_| {});
    screen.shoot(Job::Screen);
    screen.until(|app| app.card.is_some());
    assert!(screen.app.sounded.borrow().is_empty());
    let mut screen = self::screen(|_| {});
    screen.window(Section::General);
    let volume = screen.place("Volume");
    screen.click(pos2(720.0, volume.y));
    assert_eq!(screen.app.prefs.sounds, 0, "it's out of reach while they're off");
    screen.click(pos2(780.0, screen.texts.iter().filter(|(t, _)| t == "Sounds").map(|(_, at)| at.center().y).fold(0.0, f32::max)));
    assert_eq!(screen.app.prefs.sounds, 50);
    screen.drag(pos2(710.0, volume.y), pos2(810.0, volume.y));
    assert_eq!((screen.app.prefs.sounds, screen.app.prefs.loud), (100, 100));
    assert!(screen.app.prefs.shutter, "it came along");
    // A shot has its shutter, unless that's switched off by itself. And it can be the only one that's on.
    for (shutter, sounds) in [(true, 100), (false, 100), (true, 0)] {
        (screen.app.prefs.shutter, screen.app.prefs.sounds) = (shutter, sounds);
        screen.app.sounded.borrow_mut().clear();
        let before = screen.app.shots.all.len();
        screen.shoot(Job::Screen);
        screen.until(|app| app.shots.all.len() > before);
        assert_eq!(screen.app.sounded.borrow().contains(&Sound::Shot), shutter);
        assert!(sounds > 0 || screen.app.sounded.borrow().iter().all(|sound| *sound == Sound::Shot));
    }
}

#[test]
fn what_a_click_on_the_icon_does_is_one_press() {
    let mut screen = screen(|_| {});
    screen.window(Section::General);
    screen.press("Takes an area");
    assert_eq!(screen.app.prefs.icon_click, IconClick::Area);
}

#[test]
fn nothing_moves_once_it_has_settled() {
    let mut screen = screen(|_| {});
    screen.open(false);
    screen.wait(1.0);
    assert!(screen.delay > Duration::from_secs(60), "{:?} {:?}", screen.delay, screen.ctx.repaint_causes());
    for section in [Section::Shots, Section::After, Section::Capture, Section::Files, Section::Keys, Section::General, Section::About] {
        screen.window(section);
        screen.wait(1.0);
        assert!(screen.delay > Duration::from_secs(60), "{section:?} {:?}", screen.delay);
    }
}

/// A picture where every dot says where it is, opened to be drawn on.
fn drawing_on(wide: u32, high: u32) -> Screen {
    drawing_at(1.0, wide, high)
}

fn drawing_at(scale: f32, wide: u32, high: u32) -> Screen {
    let mut screen = Screen::new(scale);
    screen.app.prefs.flip(Task::Pin);
    let picture = RgbaImage::from_fn(wide, high, |x, y| image::Rgba([x as u8, y as u8, (x >> 8 << 4 | y >> 8) as u8, 255]));
    screen.app.draw_on(Taken { picture: Arc::new(picture), at: (1000, 2000), ..Default::default() });
    screen.settle();
    screen
}

impl Screen {
    fn cover(&self) -> &Cover {
        self.app.cover.as_ref().unwrap()
    }

    /// Between dots of the picture that's drawn on.
    fn drag_on(&mut self, from: (f32, f32), to: (f32, f32)) {
        let (from, to) = (self.cover().place(&self.ctx, from.0, from.1), self.cover().place(&self.ctx, to.0, to.1));
        self.drag(from, to);
    }

    /// Takes it, and says where the pin went.
    fn finished(&mut self) -> (RgbaImage, (i32, i32)) {
        self.key(Key::Enter);
        self.until(|app| app.card.is_some());
        let at = self.pc.take().into_iter().find_map(|did| if let Did::Pinned(_, _, at) = did { Some(at) } else { None }).unwrap();
        (self.saved(), at)
    }
}

/// Whether it's this part of the picture from `drawing_on`, dot for dot.
fn is_part(picture: &RgbaImage, area: Box2) -> bool {
    picture.dimensions() == (area.wide() as u32, area.high() as u32)
        && picture.enumerate_pixels().all(|(x, y, dot)| {
            let (x, y) = (x + area.left as u32, y + area.top as u32);
            dot.0 == [x as u8, y as u8, (x >> 8 << 4 | y >> 8) as u8, 255]
        })
}

#[test]
fn a_crop_gives_those_dots_and_the_pin_goes_where_they_were() {
    for scale in [1.0, 1.5] {
        let mut screen = drawing_at(scale, 400, 300);
        screen.key(Key::C);
        assert_eq!(screen.cover().frame(), Some(Box2::new(0, 0, 400, 300)));
        screen.drag_on((50.0, 40.0), (250.0, 160.0));
        assert!(screen.has("W: 200 H: 120"), "{:?}", screen.words());
        // By its corner, then all of it, then a key.
        screen.drag_on((250.0, 160.0), (270.0, 170.0));
        screen.drag_on((100.0, 100.0), (110.0, 95.0));
        screen.key(Key::ArrowRight);
        screen.held = Modifiers::SHIFT;
        screen.key(Key::ArrowDown);
        screen.held = Modifiers::NONE;
        let area = Box2::new(61, 45, 281, 175);
        assert_eq!(screen.cover().frame(), Some(area));
        screen.key(Key::Enter);
        assert_eq!((screen.cover().frame(), screen.cover().crop(), screen.cover().tool()), (None, area, Tool::Square));
        screen.wait(1.0);
        assert!(screen.delay > Duration::from_secs(60), "nothing moves any more: {:?}", screen.ctx.repaint_causes());
        let (saved, at) = screen.finished();
        assert!(is_part(&saved, area));
        assert_eq!(at, (1061, 2045));
    }
}

#[test]
fn a_crop_is_taken_by_a_double_click_the_tick_another_tool_or_done() {
    let area = Box2::new(50, 40, 250, 160);
    for how in ["double", "tick", "tool", "done"] {
        let mut screen = drawing_on(400, 300);
        screen.click(screen.app.tool_for_tests(Tool::Crop));
        screen.drag_on((50.0, 40.0), (250.0, 160.0));
        match how {
            "double" => {
                screen.point(screen.cover().place(&screen.ctx, 150.0, 100.0));
                for pressed in [true, false, true, false] {
                    screen.button(PointerButton::Primary, pressed);
                }
            }
            "tick" => screen.click(screen.app.cell_for_tests("Crop")),
            "tool" => screen.key(Key::A),
            _ => {
                screen.press("Done");
                screen.until(|app| app.card.is_some());
                assert!(is_part(&screen.saved(), area));
                continue;
            }
        }
        assert_eq!((screen.cover().frame(), screen.cover().crop()), (None, area), "{how}");
        assert_eq!(screen.app.prefs.tool, Tool::Square, "the next shot doesn't start with a crop");
    }
}

#[test]
fn marks_stay_where_they_belong_and_can_still_be_changed_after_a_crop() {
    let mut screen = drawing_on(400, 300);
    screen.key(Key::R);
    screen.drag_on((100.0, 100.0), (200.0, 150.0));
    screen.key(Key::P);
    screen.drag_on((220.0, 100.0), (259.5, 139.5));
    let before = screen.cover().marks().to_vec();
    screen.key(Key::C);
    screen.drag_on((80.0, 60.0), (300.0, 200.0));
    screen.key(Key::Enter);
    assert_eq!(screen.cover().marks(), before);
    // One is moved, and another drawn.
    screen.drag_on((100.0, 125.0), (110.0, 125.0));
    screen.key(Key::R);
    screen.drag_on((120.0, 170.0), (180.0, 190.0));
    assert_eq!((screen.cover().marks().len(), screen.cover().marks()[0].from.round()), (3, pos2(110.0, 100.0)));
    let (saved, _) = screen.finished();
    assert_eq!(saved.dimensions(), (220, 140));
    let red = |x: u32, y: u32| saved.get_pixel(x, y).0 == snap::marks::RED;
    assert!(red(30, 65) && red(40, 120) && !red(20, 65));
    // The blocks are the ones that were there, not those of a cropped shot.
    let shot = RgbaImage::from_fn(400, 300, |x, y| image::Rgba([x as u8, y as u8, (x >> 8 << 4 | y >> 8) as u8, 255]));
    let (area, blocks) = snap::effects::patch(&before[1], &shot).unwrap();
    assert_eq!(saved.get_pixel(area.left as u32 + 3 - 80, area.top as u32 + 3 - 60), blocks.get_pixel(3, 3));
}

#[test]
fn a_crop_is_undone_in_turn_with_what_was_drawn_and_can_be_made_wider_again() {
    let mut screen = drawing_on(400, 300);
    let (whole, area) = (Box2::new(0, 0, 400, 300), Box2::new(50, 40, 250, 160));
    screen.key(Key::R);
    screen.drag_on((100.0, 100.0), (200.0, 150.0));
    screen.key(Key::C);
    screen.drag_on((50.0, 40.0), (250.0, 160.0));
    screen.key(Key::Enter);
    screen.drag_on((60.0, 50.0), (90.0, 80.0));
    let mut seen = Vec::new();
    screen.held = Modifiers::CTRL;
    for key in [Key::Z, Key::Z, Key::Z, Key::Y, Key::Y, Key::Y] {
        screen.key(key);
        seen.push((screen.cover().marks().len(), screen.cover().crop()));
    }
    assert_eq!(seen, [(1, area), (1, whole), (0, whole), (1, whole), (1, area), (2, area)]);
    screen.held = Modifiers::NONE;
    // Wider than it was, as nothing was thrown away.
    screen.key(Key::C);
    assert_eq!(screen.cover().frame(), Some(area));
    screen.drag_on((250.0, 160.0), (380.0, 290.0));
    // Undo is about the frame first.
    screen.held = Modifiers::CTRL;
    screen.key(Key::Z);
    assert_eq!((screen.cover().frame(), screen.cover().marks().len()), (Some(area), 2));
    screen.held = Modifiers::NONE;
    screen.drag_on((250.0, 160.0), (380.0, 290.0));
    screen.key(Key::Enter);
    assert_eq!(screen.cover().crop(), Box2::new(50, 40, 380, 290));
    assert_eq!(screen.finished().0.dimensions(), (330, 250));
}

#[test]
fn escape_leaves_the_crop_and_not_the_picture() {
    for other in [false, true] {
        let mut screen = drawing_on(400, 300);
        let away = |screen: &mut Screen| {
            if other {
                screen.button(PointerButton::Secondary, true);
                screen.button(PointerButton::Secondary, false);
            } else {
                screen.key(Key::Escape);
            }
        };
        screen.key(Key::A);
        screen.key(Key::C);
        screen.drag_on((50.0, 40.0), (250.0, 160.0));
        // Halfway through a drag it's only that.
        let (from, to) = (screen.cover().place(&screen.ctx, 250.0, 160.0), screen.cover().place(&screen.ctx, 300.0, 200.0));
        screen.pull(from, to);
        assert_eq!(screen.cover().frame(), Some(Box2::new(50, 40, 300, 200)));
        away(&mut screen);
        assert_eq!(screen.cover().frame(), Some(Box2::new(50, 40, 250, 160)));
        screen.button(PointerButton::Primary, false);
        away(&mut screen);
        assert_eq!((screen.cover().frame(), screen.cover().crop(), screen.cover().tool()), (None, Box2::new(0, 0, 400, 300), Tool::Arrow));
        away(&mut screen);
        assert!(screen.app.cover.is_none());
    }
}

#[test]
fn a_frame_is_pulled_from_the_very_edge_of_a_picture_as_big_as_the_screen() {
    let mut screen = drawing_on(1280, 720);
    screen.key(Key::C);
    // A little beside it is close enough, and past the edge there's nothing more.
    for (from, to) in [((-6.0, -6.0), (94.0, 94.0)), ((640.0, 727.0), (640.0, 627.0)), ((1287.0, 300.0), (1400.0, 300.0)), ((1286.0, 400.0), (1206.0, 400.0))] {
        screen.drag_on(from, to);
    }
    let frame = screen.cover().frame().unwrap();
    assert!((frame.left - 100).abs() < 2 && (frame.top - 100).abs() < 2 && (frame.right - 1200).abs() < 2 && (frame.bottom - 620).abs() < 2, "{frame:?}");
    screen.drag_on((600.0, 300.0), (2000.0, -900.0));
    let moved = screen.cover().frame().unwrap();
    assert_eq!((moved.right, moved.top, moved.wide(), moved.high()), (1280, 0, frame.wide(), frame.high()));
}

#[test]
fn a_tiny_picture_can_be_cropped_too() {
    for (wide, high) in [(1, 1), (2, 1), (9, 7), (1, 300)] {
        let mut screen = drawing_on(wide, high);
        screen.key(Key::C);
        for shape in ["Square", "Four", "Wide", "Same", "Free"] {
            screen.click(screen.app.cell_for_tests(&format!("Shape({shape})")));
        }
        screen.click(screen.app.cell_for_tests("Trim"));
        screen.drag_on((0.0, 0.0), (30.0, 30.0));
        screen.drag_on((wide as f32 + 9.0, high as f32 + 9.0), (0.0, 0.0));
        let frame = screen.cover().frame().unwrap();
        assert!(!frame.is_empty() && frame.right <= wide as i32 && frame.bottom <= high as i32, "{frame:?}");
        screen.key(Key::Enter);
        assert!(is_part(&screen.finished().0, frame));
    }
}

#[test]
fn a_shape_is_kept_while_the_frame_is_pulled() {
    let mut screen = drawing_on(400, 300);
    screen.key(Key::C);
    let size = |screen: &Screen| screen.cover().frame().map(|frame| (frame.wide(), frame.high())).unwrap();
    for (cell, wanted) in [("Shape(Square)", (300, 300)), ("Shape(Wide)", (400, 225)), ("Shape(Four)", (400, 300)), ("Shape(Same)", (400, 300)), ("Shape(Square)", (300, 300))] {
        screen.click(screen.app.cell_for_tests(cell));
        assert_eq!(size(&screen), wanted, "{cell}");
    }
    screen.drag_on((350.0, 300.0), (250.0, 220.0));
    assert_eq!(screen.cover().frame(), Some(Box2::new(50, 0, 270, 220)));
    // Shift does it for one drag: a square for a new one, and else the shape it has.
    screen.click(screen.app.cell_for_tests("Shape(Free)"));
    screen.held = Modifiers::SHIFT;
    screen.drag_on((300.0, 100.0), (360.0, 120.0));
    assert_eq!(screen.cover().frame(), Some(Box2::new(300, 100, 360, 160)));
    screen.held = Modifiers::NONE;
    screen.drag_on((360.0, 130.0), (330.0, 130.0));
    screen.held = Modifiers::SHIFT;
    screen.drag_on((330.0, 160.0), (390.0, 160.0));
    assert_eq!(size(&screen), (90, 180));
}

#[test]
fn plain_edges_are_left_out_but_not_what_is_drawn_on_them() {
    let mut screen = screen(|_| {});
    let picture = RgbaImage::from_fn(400, 300, |x, y| image::Rgba(if (100..220).contains(&x) && (60..180).contains(&y) { [x as u8, y as u8, 0, 255] } else { [255; 4] }));
    screen.app.draw_on(Taken { picture: Arc::new(picture), at: (0, 0), ..Default::default() });
    screen.settle();
    screen.key(Key::C);
    screen.click(screen.app.cell_for_tests("Trim"));
    assert_eq!(screen.cover().frame(), Some(Box2::new(100, 60, 220, 180)));
    screen.click(screen.app.cell_for_tests("Trim"));
    assert!(screen.has("No plain edges"));
    screen.key(Key::Escape);
    screen.key(Key::L);
    screen.drag_on((160.0, 120.0), (300.0, 120.0));
    screen.key(Key::C);
    screen.click(screen.app.cell_for_tests("Trim"));
    let frame = screen.cover().frame().unwrap();
    assert_eq!((frame.left, frame.top, frame.bottom), (100, 60, 180));
    assert!((302..306).contains(&frame.right), "{frame:?}");
}

#[test]
fn what_was_cropped_off_is_not_in_the_way() {
    let mut screen = drawing_on(400, 300);
    screen.key(Key::R);
    screen.drag_on((300.0, 200.0), (380.0, 280.0));
    screen.key(Key::C);
    screen.drag_on((50.0, 40.0), (250.0, 160.0));
    screen.key(Key::Enter);
    // Where that mark would be there's nothing now: a click with the other button closes, and doesn't take it away.
    screen.drag_on((300.0, 200.0), (340.0, 240.0));
    assert_eq!(screen.cover().marks().len(), 1);
    screen.point(screen.cover().place(&screen.ctx, 300.0, 240.0));
    screen.button(PointerButton::Secondary, true);
    assert!(screen.app.cover.is_none());
}

#[test]
fn taking_a_shot_has_no_crop_as_an_area_is_one_already() {
    let mut screen = screen(|_| {});
    screen.shoot(Job::Area);
    screen.key(Key::C);
    assert_eq!((screen.cover().tool(), screen.cover().frame()), (Tool::Area, None));
}

#[test]
fn undo_in_the_middle_of_drawing_takes_that_back() {
    let mut screen = drawing_on(400, 300);
    screen.key(Key::R);
    let (from, to) = (screen.cover().place(&screen.ctx, 100.0, 100.0), screen.cover().place(&screen.ctx, 200.0, 200.0));
    screen.pull(from, to);
    screen.held = Modifiers::CTRL;
    screen.key(Key::Z);
    screen.button(PointerButton::Primary, false);
    screen.settle();
    assert!(screen.cover().marks().is_empty());
}

fn popup_open() -> Screen {
    let mut s = Screen::new(1.0);
    s.open(false);
    s
}

/// A new version, as if it had been found.
pub fn found(s: &Screen, stage: Stage) {
    s.app.updates.pretend("9.8.7", &["Shoots quicker", "Longer videos"], stage);
}

#[test]
fn a_new_version_is_told_about_on_the_corner() {
    let mut s = popup_open();
    let (words, size) = (s.words().len(), s.size());
    found(&s, Stage::Found);
    s.wait(0.5);
    // Only the badge: the popup keeps its size and its words.
    assert_eq!((s.words().len(), s.size()), (words, size));
    assert!(s.delay > Duration::from_secs(3600), "it rests");
    // The half of it that's outside the popup counts as well, and doesn't close it.
    let sheet = Rect::from_min_size(Pos2::ZERO, size).shrink(ROOM);
    s.click(sheet.right_top() + vec2(2.0, -2.0));
    s.wait(0.5);
    assert_eq!(s.words(), ["Snap 9.8.7", "Shoots quicker", "Longer videos", "Later", "Update"]);
    s.press("Update");
    assert_eq!(s.app.updates.stage(), Stage::Getting(0));
    for (stage, words) in [
        (Stage::Getting(62), &["Getting 9.8.7", "62%", "Stop"][..]),
        (Stage::Ready, &["Got 9.8.7", "Waits until it’s free", "Stop"]),
        (Stage::Starting, &["Starting 9.8.7", "One moment"]),
        (Stage::Trouble("It didn’t start. The old one is back".into()), &["Didn’t update", "It didn’t start. The old one is back", "Later", "Again"]),
        (Stage::Done, &["Snap is up to date", "This is the new version", "OK"]),
    ] {
        found(&s, stage.clone());
        s.wait(0.5);
        assert_eq!(s.words(), words);
        assert!(s.delay > Duration::from_secs(3600), "{stage:?} wants another frame");
        let sheet = Rect::from_min_size(Pos2::ZERO, s.size()).shrink(ROOM + 7.0);
        assert!(s.texts.iter().all(|(_, rect)| sheet.contains_rect(*rect)), "{stage:?} sticks out");
    }
    // Once it's been read that it's up to date, that goes.
    s.press("OK");
    s.wait(0.5);
    assert_ne!(s.app.updates.stage(), Stage::Done);
    assert_eq!((s.app.page, s.size()), (Page::Main, size));
}

/// The badge goes, and it can still be had from the menu and from the About page.
#[test]
fn later_leaves_it_one_press_away() {
    let mut s = popup_open();
    let size = s.size();
    found(&s, Stage::Found);
    s.wait(0.5);
    let sheet = Rect::from_min_size(Pos2::ZERO, size).shrink(ROOM);
    s.click(sheet.right_top() + vec2(2.0, -2.0));
    s.wait(0.5);
    s.press("Later");
    s.wait(0.5);
    assert_eq!((s.app.updates.stage(), s.app.page, s.size()), (Stage::Quiet, Page::Main, size));
    assert!(!s.app.updates.dot());
    let sheet = Rect::from_min_size(Pos2::ZERO, size).shrink(ROOM);
    assert!(!notice::on_badge(&s.app.updates, sheet, sheet.right_top()));
    s.open(true);
    assert_eq!(s.words()[0], "Update to 9.8.7");
    s.press("Update to 9.8.7");
    s.wait(0.5);
    assert_eq!((s.app.updates.stage(), s.app.page), (Stage::Getting(0), Page::News));
    // Stopped, it's as left alone as before.
    s.press("Stop");
    found(&s, Stage::Quiet);
    s.wait(0.5);
    assert!(s.words().contains(&"Update") && s.words().contains(&"Later"));
    s.app.open_window(Section::About);
    s.settle();
    assert!(s.words().contains(&"Snap 9.8.7") && s.words().contains(&"Update"), "{:?}", s.words());
    // Escape goes back to the popup first.
    s.app.close();
    s.open(false);
    s.app.page = Page::News;
    s.wait(0.3);
    s.key(Key::Escape);
    assert_eq!(s.app.page, Page::Main);
}

/// The bar and Alt + F4 can ask for it, also when nothing is drawn.
#[test]
fn closing_a_window_leaves_snap_running() {
    let mut s = popup_open();
    for big in [false, true] {
        if big {
            s.app.open_window(Section::General);
        }
        let mut input = RawInput::default();
        input.viewports.entry(input.viewport_id).or_default().events.push(egui::ViewportEvent::Close);
        let out = s.ctx.clone().run_logic(&input, |ctx| s.app.asked_to_close(ctx));
        assert!(out.viewport_commands.values().flatten().any(|command| *command == egui::ViewportCommand::CancelClose), "all of Snap would end");
        assert!(s.app.panel.is_none());
    }
}

/// Every time it opens until there's an answer, and never after.
#[test]
fn it_asks_once_how_someone_wants_new_versions() {
    const ASKS: &str = "Keep Snap up to date?";
    for (answer, on, auto) in [("Automatically", true, true), ("Just tell me", true, false), ("No", false, false)] {
        let mut s = Screen::new(1.0);
        s.open(false);
        let (small, page) = (s.size(), s.app.page);
        assert!(!s.words().contains(&ASKS));
        s.app.updates.pretend_new();
        for _ in 0..2 {
            s.app.close();
            s.open(false);
            assert_eq!(s.size() - small, vec2(0.0, 114.0));
            assert!(s.words().contains(&ASKS) && s.app.page == page);
            assert!(!s.app.updates.on() && !s.folder.join("updates.json").exists(), "nothing goes online before that");
        }
        // Beside its buttons nothing happens, and the popup stays.
        s.press(ASKS);
        assert!(s.app.updates.asks() && s.words().contains(&ASKS) && s.app.page == page);
        s.press(answer);
        s.wait(0.5);
        assert_eq!((s.app.updates.on(), s.app.updates.auto()), (on, auto));
        assert!(!s.words().contains(&ASKS) && s.app.page == page);
        s.app.close();
        s.open(false);
        assert!(!s.words().contains(&ASKS) && s.size() == small);
        s.window(Section::About);
        s.press("Update automatically");
        assert_eq!((s.app.updates.on(), s.app.updates.auto()), (on, !auto));
    }
}

#[test]
fn looking_for_versions_is_off_until_its_switched_on() {
    let mut s = Screen::new(1.0);
    s.window(Section::About);
    let said = s.folder.join("updates.json");
    assert!(!s.app.updates.on() && !said.exists());
    s.press("Tell me about new versions");
    assert!(s.app.updates.on() && std::fs::read_to_string(&said).unwrap().contains("\"on\": true"));
    found(&s, Stage::Found);
    s.wait(0.5);
    assert!(s.words().contains(&"Longer videos") && !s.words().iter().any(|words| words.starts_with("New in")));
    s.press("Tell me about new versions");
    assert!(!s.app.updates.on());
    // Putting everything back switches it off too.
    s.press("Tell me about new versions");
    s.app.open_window(Section::General);
    s.settle();
    s.press("Reset settings");
    s.press("Reset");
    assert!(!s.app.updates.on());
}

/// Not while something would be gone afterwards, and the new one gets the keys.
#[test]
fn a_new_version_waits_until_its_free_and_gets_the_keys() {
    let mut s = popup_open();
    assert!(s.app.is_free());
    s.app.busy = Some(Instant::now());
    assert!(!s.app.is_free());
    s.app.busy = None;
    s.app.machine.pin(RgbaImage::new(4, 4), (0, 0), machine::PinLook { edge: true, shadow: true, solid: 100, step: 10, still: true, quiet: false });
    assert!(!s.app.is_free());
    s.app.machine.unpin_all();
    assert!(s.app.is_free());
    s.app.hear();
    let keys = |s: &Screen| s.pc.did.lock().unwrap().iter().rev().find_map(|did| if let Did::Heard(many) = did { Some(*many) } else { None });
    assert!(keys(&s) > Some(0));
    found(&s, Stage::Starting);
    s.app.lend_keys();
    assert_eq!(keys(&s), Some(0));
    found(&s, Stage::Trouble("It didn’t start. The old one is back".into()));
    s.app.lend_keys();
    assert!(keys(&s) > Some(0));
}

#[test]
fn about_leads_to_the_site_the_source_and_someone_to_write_to() {
    let mut s = Screen::new(1.0);
    s.window(Section::About);
    let new = &*format!("New in {VERSION}");
    for link in ["Website", "Source code", new, "Contact"] {
        s.press(link);
    }
    s.wait(0.5);
    // A PC without anything to write mail with still says where to.
    assert!(s.words().contains(&popup::links::CONTACT) && !s.words().contains(&"Contact"), "{:?}", s.words());
}

/// The log is written before a version goes out, and its first line has to fit into its row.
#[test]
fn the_log_starts_with_this_version() {
    let (version, line) = popup::links::newest(CHANGELOG).expect("CHANGELOG.md has no newest version");
    assert_eq!(version, VERSION, "CHANGELOG.md doesn't have this version yet");
    assert!(line.chars().count() <= 60 && !line.contains(['*', '`', '[', '#']), "{line}");
}

#[test]
fn the_wheel_opens_the_settings_wherever_it_was() {
    // While it's closed, over the popup, over its menu, and over the popup as it's going.
    for before in 0..4 {
        let mut s = screen(|_| {});
        if before > 0 {
            s.open(before == 2);
        }
        if before == 3 {
            s.app.close();
        }
        s.tell.send(Event::Middle).unwrap();
        s.frame(Vec::new());
        assert!(s.app.panel.is_some(), "{before}");
        s.tell.send(Event::Shown).unwrap();
        s.settle();
        assert!(s.app.panel.is_some() && s.app.panel.as_ref().unwrap().section == window::Section::Capture, "{before}");
        // Once more, and they stay on the page they're on.
        s.app.panel.as_mut().unwrap().section = window::Section::About;
        s.tell.send(Event::Middle).unwrap();
        s.settle();
        assert!(s.app.panel.is_some() && !(s.app.panel.as_ref().unwrap().section == window::Section::Capture), "{before}");
    }
}
