//! The app without a window: frames are run by hand on a made-up PC, and what's drawn is read back.

use super::*;
use bake::Paper;
use eframe::egui::{Event as E, Modifiers, RawInput, Shape};
use machine::{Did, MadeUp};
use snap::{marks::Tool, prefs::{CardClick, IconClick, Way}};
use window::Section;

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
        let folder = std::env::temp_dir().join(format!("snap-app-{}-{}", std::process::id(), MANY.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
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
        for _ in 0..1000 {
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
            () if self.app.panel.is_some() => WINDOW,
            () => self.app.whole(),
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
fn every_settings_page_is_drawn_with_everything_open() {
    for advanced in [false, true] {
        let mut screen = screen(|prefs| prefs.advanced = advanced);
        for section in [Section::After, Section::Capture, Section::Files, Section::Keys, Section::General, Section::About, Section::Shots] {
            screen.window(section);
            screen.app.panel.as_mut().unwrap().scroll = 9999.0;
            screen.settle();
            assert!(screen.texts.iter().all(|(_, rect)| rect.right() <= WINDOW.x), "{section:?}");
        }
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
    // Also what's behind the advanced options, which stay the way they are.
    screen.key(Key::Escape);
    screen.write("magnifier square");
    screen.press("Square magnifying glass");
    assert!(screen.app.prefs.lens_square && !screen.app.prefs.advanced);
    screen.write("nonsense");
    assert!(screen.has("Nothing like that"));
    screen.press("Files");
    assert!(screen.has("Named after") && screen.has("Find a setting"));
}

#[test]
fn every_setting_can_be_found_by_its_own_name() {
    let mut screen = screen(|_| {});
    screen.window(Section::After);
    for words in ["Show a small card", "Corner of the card", "How solid pins are", "Wait before", "Hide Stash and Swap", "Fixed size", "Saved as", "Big ones become a JPG", "Pick a colour", "Take everything", "Sounds", "Reset settings"] {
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
    screen.click(pos2(620.0, volume.y));
    assert_eq!(screen.app.prefs.sounds, 0, "it's out of reach while they're off");
    screen.click(pos2(780.0, screen.texts.iter().filter(|(t, _)| t == "Sounds").map(|(_, at)| at.center().y).fold(0.0, f32::max)));
    assert_eq!(screen.app.prefs.sounds, 50);
    let end = screen.place("50%");
    screen.drag(pos2(end.x - 110.0, end.y), pos2(end.x + 40.0, end.y));
    assert_eq!((screen.app.prefs.sounds, screen.app.prefs.loud), (100, 100));
    assert!(screen.has("100%"));
    // A shot has its shutter, unless that's switched off by itself.
    for shutter in [true, false] {
        screen.app.prefs.shot_sound = shutter;
        screen.app.sounded.borrow_mut().clear();
        let before = screen.app.shots.all.len();
        screen.shoot(Job::Screen);
        screen.until(|app| app.shots.all.len() > before);
        assert_eq!(screen.app.sounded.borrow().contains(&Sound::Shot), shutter);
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
