//! Faults that were there once, each with what showed it.

use super::*;

fn icon(screen: &mut Screen) {
    screen.tell.send(Event::Opened { menu: false }).unwrap();
    screen.tell.send(Event::Shown).unwrap();
}

fn popup_is_there(screen: &Screen) -> bool {
    let app = &screen.app;
    app.open && app.card.is_none() && app.cover.is_none() && app.panel.is_none() && screen.has("Snap") && screen.has("Clipboard")
}

#[test]
fn a_click_on_the_icon_opens_the_popup_whatever_was_there() {
    // A card: coming in, there, and fading.
    for after in [0.0, 1.0, 2.9] {
        let mut screen = screen(|_| {});
        screen.shoot(Job::Screen);
        screen.until(|app| app.card.is_some());
        screen.wait(after - 0.6);
        icon(&mut screen);
        screen.settle();
        screen.wait(4.0);
        assert!(popup_is_there(&screen), "{after}: {:?}", screen.words());
    }
    // A shot on its way at any moment, and then an area being chosen.
    for frames in 0..12 {
        for job in [Job::Screen, Job::Area, Job::Words] {
            let mut screen = screen(|_| {});
            screen.app.start(job, false);
            for _ in 0..frames {
                screen.frame(Vec::new());
                std::thread::sleep(Duration::from_millis(3));
            }
            icon(&mut screen);
            screen.settle();
            screen.settle();
            screen.wait(4.0);
            assert!(popup_is_there(&screen), "{job:?} {frames}: {:?}", screen.words());
            // And a key takes the next one.
            screen.until(|app| app.busy.is_none());
            screen.shoot(Job::Area);
            assert!(screen.app.cover.is_some());
        }
    }
}

#[test]
fn a_shot_that_ends_while_the_popup_is_open_is_told_there() {
    let mut screen = screen(|_| {});
    screen.app.start(Job::Screen, false);
    icon(&mut screen);
    screen.until(|app| app.shots.all.len() == 1);
    assert!(popup_is_there(&screen) && screen.has("Copied and saved"), "{:?}", screen.words());
}

#[test]
fn a_shot_that_still_asks_waits_for_the_popup_to_close() {
    for card_first in [false, true] {
        let mut screen = screen(|prefs| prefs.tasks = Way::Ask.tasks());
        screen.app.start(Job::Screen, false);
        if card_first {
            screen.until(|app| app.card.is_some());
        }
        icon(&mut screen);
        screen.settle();
        screen.settle();
        assert!(popup_is_there(&screen));
        screen.key(Key::Escape);
        screen.wait(0.5);
        assert!(screen.app.card.is_some() && screen.has("Pin"), "{:?}", screen.words());
    }
}

#[test]
fn a_shot_being_drawn_on_is_kept_when_the_icon_is_clicked() {
    let mut screen = screen(|prefs| prefs.flip(Task::Draw));
    screen.shoot(Job::Screen);
    screen.until(|app| app.cover.is_some());
    icon(&mut screen);
    screen.until(|app| app.shots.all.len() == 1);
    assert!(popup_is_there(&screen));
}

#[test]
fn a_card_never_comes_while_the_next_shot_is_taken() {
    let mut screen = screen(|_| {});
    screen.shoot(Job::Area);
    let taken = Taken { picture: Arc::new(screen.pc.grab.picture.clone()), at: (0, 0), ..Default::default() };
    screen.app.carried(taken, Done { copied: true, ..Default::default() }, true);
    screen.settle();
    assert!(screen.app.card.is_none() && screen.app.cover.is_some());
    screen.key(Key::Escape);
    assert!(screen.app.card.is_none() && screen.app.cover.is_none());
}

#[test]
fn undoing_or_clearing_while_a_mark_is_pulled_out_is_safe() {
    for clear in [false, true] {
        for before in [0, 1] {
            let mut screen = screen(|_| {});
            screen.shoot(Job::Area);
            screen.key(Key::R);
            if before == 1 {
                screen.drag(pos2(300.0, 250.0), pos2(400.0, 330.0));
            }
            let marks = |screen: &Screen| screen.app.cover.as_ref().unwrap().marks().to_vec();
            let was = marks(&screen);
            screen.pull(pos2(600.0, 450.0), pos2(700.0, 550.0));
            screen.held = if clear { Modifiers::SHIFT } else { Modifiers::CTRL };
            screen.key(if clear { Key::Delete } else { Key::Z });
            screen.held = Modifiers::NONE;
            screen.at = pos2(720.0, 560.0);
            screen.frame(vec![E::PointerMoved(screen.at)]);
            screen.button(PointerButton::Primary, false);
            screen.settle();
            assert_eq!(marks(&screen), if clear { Vec::new() } else { was });
        }
    }
}

#[test]
fn a_mark_that_was_only_begun_leaves_nothing_behind() {
    for other in [false, true] {
        let mut screen = screen(|_| {});
        screen.shoot(Job::Area);
        screen.key(Key::R);
        screen.drag(pos2(300.0, 250.0), pos2(400.0, 330.0));
        screen.point(pos2(600.0, 450.0));
        screen.button(PointerButton::Primary, true);
        if other { screen.button(PointerButton::Secondary, true) } else { screen.key(Key::Escape) }
        screen.button(PointerButton::Primary, false);
        assert_eq!(screen.app.cover.as_ref().unwrap().marks().len(), 1);
        // And undoing goes straight to what was there before.
        screen.held = Modifiers::CTRL;
        screen.key(Key::Z);
        assert!(screen.app.cover.as_ref().unwrap().marks().is_empty());
    }
}

#[test]
fn enter_picks_the_colour_the_arrows_went_to() {
    let mut screen = screen(|_| {});
    screen.shoot(Job::Colour);
    screen.point(pos2(300.0, 300.0));
    screen.key(Key::Enter);
    assert!(screen.pc.take().contains(&Did::Words("#FAFAFC".into())) && screen.app.shots.all.is_empty());
}

#[test]
fn enter_takes_the_window_when_a_window_is_wanted() {
    let mut screen = screen(|prefs| prefs.windows = false);
    screen.app.start(Job::Window, true);
    screen.until(|app| app.cover.is_some());
    screen.point(pos2(600.0, 100.0));
    screen.key(Key::Enter);
    screen.until(|app| app.card.is_some());
    assert!(screen.pc.take().contains(&Did::Copied(960, 520)));
}

/// Two screens, the second one left of the main one.
fn two_screens(change: impl FnOnce(&mut Prefs)) -> Screen {
    let mut pc = MadeUp::default();
    pc.grab.picture = RgbaImage::from_pixel(1600, 720, image::Rgba([40, 40, 40, 255]));
    pc.grab.origin = (-800, 0);
    pc.grab.screens = vec![Box2::new(800, 0, 1600, 720), Box2::new(0, 0, 800, 720)];
    (pc.grab.panes, pc.grab.pointer) = (Vec::new(), (1200, 360));
    let mut screen = Screen::on(pc, 1.0);
    change(&mut screen.app.prefs);
    screen
}

#[test]
fn an_area_stays_on_the_screen_where_it_was_begun() {
    let mut screen = two_screens(|prefs| (prefs.one_screen, prefs.quick) = (true, false));
    screen.shoot(Job::Area);
    screen.drag(pos2(1000.0, 200.0), pos2(500.0, 400.0));
    assert!(screen.has("X: 0 Y: 200 W: 201 H: 201"), "{:?}", screen.words());
    // Also when its edge is pulled over to the other one.
    screen.drag(pos2(1001.0, 300.0), pos2(300.0, 300.0));
    assert!(screen.has("X: 0 Y: 200 W: 1 H: 201"), "{:?}", screen.words());
    screen.key(Key::Enter);
    screen.until(|app| app.card.is_some());
    assert!(screen.pc.take().contains(&Did::Copied(1, 201)));
}

#[test]
fn a_fixed_size_is_that_size_also_near_the_edge() {
    let mut screen = screen(|prefs| prefs.fixed = Some((640, 480)));
    screen.shoot(Job::Area);
    screen.click(pos2(1000.0, 600.0));
    screen.until(|app| app.card.is_some());
    assert!(screen.pc.take().contains(&Did::Copied(640, 480)));
    // One that's bigger than the screen is as much as there is.
    let mut screen = self::screen(|prefs| prefs.fixed = Some((1920, 480)));
    screen.shoot(Job::Area);
    screen.click(pos2(1000.0, 600.0));
    screen.until(|app| app.card.is_some());
    assert!(screen.pc.take().contains(&Did::Copied(1280, 480)));
}

#[test]
fn two_shots_in_one_second_are_two_files() {
    let pc = MadeUp::default();
    let prefs = Prefs::default();
    let taken = |shade| Taken { picture: Arc::new(RgbaImage::from_pixel(40, 30, image::Rgba([shade, 0, 0, 255]))), at: (0, 0), ..Default::default() };
    let files: std::collections::HashSet<PathBuf> = std::thread::scope(|s| {
        let all: Vec<_> = (0..12).map(|shade| { let (pc, prefs, taken) = (&pc, &prefs, taken(shade)); s.spawn(move || save(pc, prefs, &taken, false, 1).unwrap().unwrap().file) }).collect();
        all.into_iter().map(|one| one.join().unwrap()).collect()
    });
    assert_eq!(files.len(), 12);
    let _ = std::fs::remove_dir_all(&pc.folder);
}

#[test]
fn a_name_with_another_ending_never_writes_over_a_file() {
    let pc = MadeUp::default();
    let prefs = Prefs { format: Format::Jpg, ..Default::default() };
    let taken = Taken { picture: Arc::new(RgbaImage::from_pixel(40, 30, image::Rgba([9, 9, 9, 255]))), at: (0, 0), ..Default::default() };
    // The made-up dialog says "asked.png", and nobody was asked about the JPG beside it.
    let folder = names::folder(&pc.pictures().join(NAME), prefs.sub, pc.when(), "");
    snap::disk::write(&folder.join("asked.jpg"), b"someone's").unwrap();
    let file = save(&pc, &prefs, &taken, true, 1).unwrap().unwrap().file;
    assert_eq!(file, folder.join("asked (2).jpg"));
    assert_eq!(std::fs::read(folder.join("asked.jpg")).unwrap(), b"someone's");
    // With the right one Windows has asked already.
    let prefs = Prefs::default();
    assert_eq!(save(&pc, &prefs, &taken, true, 1).unwrap().unwrap().file, folder.join("asked.png"));
    assert_eq!(save(&pc, &prefs, &taken, true, 1).unwrap().unwrap().file, folder.join("asked.png"));
    let _ = std::fs::remove_dir_all(&pc.folder);
}

/// Where nothing can be saved, as its folder is a file.
fn nowhere(screen: &mut Screen) {
    let file = screen.folder.join("a file");
    snap::disk::write(&file, b"x").unwrap();
    screen.app.prefs.folder = Some(file);
}

#[test]
fn saving_from_the_card_says_so_only_once_it_is_true() {
    // The card stays, however long the saving takes.
    let mut screen = screen(|prefs| (prefs.tasks, prefs.card_stays) = (Way::Copy.tasks(), 0));
    nowhere(&mut screen);
    screen.shoot(Job::Screen);
    screen.until(|app| app.card.is_some());
    let taken = screen.app.card.as_ref().unwrap().taken.clone();
    screen.app.grant(card::Wish::Save, taken.clone());
    assert!(screen.app.toast.is_none());
    screen.until(|app| app.toast.is_some());
    assert!(screen.app.toast.as_ref().is_some_and(|toast| toast.bad), "{:?}", screen.words());
    // The card may have gone by then, and it's still told.
    screen.app.put_card_away();
    screen.app.grant(card::Wish::Save, taken.clone());
    screen.until(|app| app.card.is_some());
    assert!(screen.words().iter().any(|words| words.contains("save")), "{:?}", screen.words());
    // And when it does work.
    screen.app.prefs.folder = None;
    screen.app.grant(card::Wish::Save, taken);
    screen.until(|app| !app.shots.all.is_empty());
    assert_eq!(screen.app.shots.all.len(), 1);
    assert!(screen.app.toast.as_ref().is_some_and(|toast| !toast.bad));
}

#[test]
fn a_card_keeps_its_own_shot_when_an_earlier_one_is_saved() {
    // The card stays, however long the saving takes.
    let mut screen = screen(|prefs| (prefs.tasks, prefs.card_stays) = (Way::Copy.tasks(), 0));
    let earlier = Taken { picture: Arc::new(RgbaImage::new(10, 10)), at: (0, 0), ..Default::default() };
    screen.shoot(Job::Screen);
    screen.until(|app| app.card.is_some());
    screen.app.grant(card::Wish::Save, earlier);
    screen.until(|app| app.shots.all.len() == 1);
    assert_eq!(screen.app.card.as_ref().unwrap().taken.picture.dimensions(), (1280, 720));
}

#[test]
fn asked_what_to_do_it_asks_also_when_the_window_was_open() {
    let mut screen = screen(|prefs| prefs.tasks = Way::Ask.tasks());
    screen.window(Section::Files);
    screen.shoot(Job::Screen);
    screen.until(|app| app.card.is_some());
    screen.press("Save");
    screen.until(|app| app.shots.all.len() == 1);
    // The window comes back after it.
    screen.app.put_card_away();
    screen.settle();
    assert!(screen.app.panel.as_ref().is_some_and(|panel| panel.section == Section::Files));
}

#[test]
fn a_shot_that_still_asks_is_not_lost_by_not_drawing_on_it() {
    let mut screen = screen(|prefs| prefs.tasks = Way::Ask.tasks());
    screen.shoot(Job::Screen);
    screen.until(|app| app.card.is_some());
    screen.press("Draw");
    screen.until(|app| app.cover.is_some());
    screen.key(Key::Escape);
    screen.until(|app| app.card.is_some());
    assert!(screen.has("Pin"));
}

#[test]
fn a_key_pressed_after_the_page_was_left_is_not_taken() {
    let mut screen = screen(|_| {});
    let before = screen.app.prefs.keys.clone();
    screen.window(Section::Keys);
    screen.app.asking = Some((Job::Words, 0));
    screen.press("Files");
    assert!(screen.app.asking.is_none());
    screen.app.tell.send(News::Pressed(Job::Words, 0, Some(Combo::just(0x74)))).unwrap();
    screen.settle();
    assert_eq!(screen.app.prefs.keys, before);
}

#[test]
fn something_that_breaks_on_the_side_is_told_and_the_next_shot_goes_on() {
    let mut screen = screen(|_| {});
    (screen.app.busy, screen.app.asking) = (Some(Instant::now()), Some((Job::Words, 0)));
    screen.app.aside(|_| panic!("on purpose"));
    screen.settle();
    assert!(screen.app.busy.is_none() && screen.app.asking.is_none() && screen.app.card.is_some());
    screen.shoot(Job::Area);
    assert!(screen.app.cover.is_some());
}

#[test]
fn a_list_that_cannot_be_written_is_told_on_the_card() {
    let mut screen = screen(|_| {});
    std::fs::create_dir_all(screen.folder.join("shots.json")).unwrap();
    screen.shoot(Job::Screen);
    screen.until(|app| app.card.is_some());
    assert!(screen.app.toast.as_ref().is_some_and(|toast| toast.bad));
}

#[test]
fn the_popup_does_not_wait_for_a_save() {
    let mut screen = screen(|_| {});
    let file = screen.folder.join("settings.json");
    // Under Wine and in tests there's no icon, so any other place will do.
    screen.app.prefs.anchor = Some((7, 9));
    screen.app.keep_prefs();
    let before = std::fs::read(&file).unwrap();
    screen.open(false);
    assert!(screen.app.elsewhere);
    assert_eq!(std::fs::read(&file).unwrap(), before);
    screen.app.close();
    screen.settle();
    assert!(!screen.app.elsewhere);
    assert_eq!(Prefs::load(&file).unwrap().anchor, screen.app.prefs.anchor);
    assert_ne!(screen.app.prefs.anchor, Some((7, 9)));
}

#[test]
fn small_pictures_do_not_pile_up() {
    let mut screen = screen(|_| {});
    for at in 0..300 {
        let file = PathBuf::from(format!("{at}.png"));
        screen.app.tell.send(News::Thumb(file, Some(RgbaImage::new(4, 4)))).unwrap();
    }
    screen.settle();
    assert!(screen.app.thumbs.len() <= 60);
    assert!(screen.app.thumbs.contains_key(Path::new("299.png")));
}

#[test]
fn only_the_popups_own_small_pictures_outlast_the_window() {
    let mut screen = screen(|_| {});
    let file = |at: u32| PathBuf::from(format!("{at}.png"));
    screen.app.shots.all = (0..20).map(|at| Shot { file: file(at), gone: at == 1, ..Default::default() }).collect();
    screen.app.open_window(Section::Shots);
    for at in 0..20 {
        screen.app.tell.send(News::Thumb(file(at), Some(RgbaImage::new(4, 4)))).unwrap();
    }
    screen.app.take_news();
    assert!(screen.app.thumbs.len() >= 20);
    screen.app.close();
    let mut left: Vec<_> = screen.app.thumbs.keys().cloned().collect();
    left.sort();
    assert_eq!(left, [file(0), file(2), file(3)]);
}

#[test]
fn a_drawing_on_a_shot_from_the_list_knows_its_app() {
    let mut screen = screen(|_| {});
    screen.shoot(Job::Window);
    screen.until(|app| app.card.is_some());
    assert_eq!(screen.app.shots.all[0].app, "Browser");
    let shot = screen.app.shots.all[0].clone();
    screen.app.grant_shot(card::Wish::Draw, &shot);
    screen.until(|app| app.cover.is_some());
    screen.key(Key::Enter);
    screen.until(|app| app.shots.all.len() == 2);
    assert_eq!(screen.app.shots.all[0].app, "Browser");
}

#[test]
fn an_empty_text_goes_when_another_mark_is_taken_away() {
    let mut screen = screen(|_| {});
    screen.shoot(Job::Area);
    screen.key(Key::R);
    screen.drag(pos2(300.0, 250.0), pos2(400.0, 330.0));
    screen.key(Key::T);
    screen.click(pos2(700.0, 500.0));
    screen.point(pos2(350.0, 290.0));
    screen.button(PointerButton::Secondary, true);
    screen.button(PointerButton::Secondary, false);
    assert!(screen.app.cover.as_ref().unwrap().marks().is_empty());
}

#[test]
fn quitting_waits_for_a_shot_that_is_being_saved() {
    let mut screen = screen(|_| {});
    let taken = Taken { picture: Arc::new(screen.pc.grab.picture.clone()), at: (0, 0), ..Default::default() };
    screen.app.carry(taken);
    screen.app.finish();
    assert!(screen.app.shots.all.first().is_some_and(|shot| shot.file.exists()));
}

#[test]
fn shots_that_are_gone_go_from_the_list_when_the_popup_opens() {
    let mut screen = screen(|_| {});
    for _ in 0..2 {
        screen.shoot(Job::Screen);
        screen.until(|app| app.card.is_some());
        screen.app.put_card_away();
    }
    std::fs::remove_file(&screen.app.shots.all[1].file).unwrap();
    screen.open(false);
    screen.until(|app| app.shots.all.len() == 1);
    assert!(screen.app.shots.all[0].file.exists());
}

#[test]
fn the_keys_are_asked_for_again_after_sleep_and_after_being_locked() {
    let mut screen = screen(|_| {});
    let heard = |screen: &mut Screen| {
        screen.tell.send(Event::Back).unwrap();
        screen.settle();
        screen.pc.take().iter().any(|did| matches!(did, Did::Heard(many) if *many > 0))
    };
    assert!(heard(&mut screen));
    // Not while a new one is being chosen: that would press the old one.
    screen.app.asking = Some((Job::Area, 0));
    assert!(!heard(&mut screen));
}

#[test]
fn a_picture_that_is_too_big_for_the_graphics_card_can_still_be_drawn_on() {
    let mut screen = screen(|_| {});
    let most = screen.ctx.input(|i| i.max_texture_side) as u32;
    let taken = Taken { picture: Arc::new(RgbaImage::from_pixel(400, most * 3, image::Rgba([9, 90, 200, 255]))), at: (0, 0), ..Default::default() };
    screen.app.draw_on(taken);
    screen.settle();
    screen.key(Key::Enter);
    screen.until(|app| app.card.is_some());
    assert_eq!(screen.saved().dimensions(), (400, most * 3), "what's saved is whole");
}

#[test]
fn a_card_that_waits_and_what_comes_after_it_draw_nothing_anew() {
    let mut screen = screen(|prefs| prefs.tasks = Way::Ask.tasks());
    screen.shoot(Job::Screen);
    screen.until(|app| app.card.is_some());
    screen.wait(1.0);
    assert!(screen.delay > Duration::from_secs(60), "{:?}", screen.ctx.repaint_causes());
    screen.app.put_card_away();
    screen.wait(1.0);
    assert!(screen.delay > Duration::from_secs(60), "{:?}", screen.ctx.repaint_causes());
}

/// The way it comes from the bar or Alt + F4, also when nothing is drawn.
fn close_window(screen: &mut Screen) {
    let mut input = RawInput::default();
    input.viewports.entry(input.viewport_id).or_default().events.push(egui::ViewportEvent::Close);
    let out = screen.ctx.clone().run_logic(&input, |ctx| screen.app.asked_to_close(ctx));
    assert!(out.viewport_commands.values().flatten().any(|command| *command == egui::ViewportCommand::CancelClose), "all of Snap would end");
    screen.wait(0.5);
}

#[test]
fn closing_a_window_leaves_snap_running() {
    let mut screen = screen(|_| {});
    // Hidden, there's nothing to close.
    close_window(&mut screen);
    assert!(!screen.app.leaving);
    screen.window(Section::General);
    close_window(&mut screen);
    assert!(screen.app.panel.is_none() && !screen.app.open);
    screen.open(false);
    close_window(&mut screen);
    assert!(!screen.app.open && !screen.app.leaving);
    screen.shoot(Job::Screen);
    screen.until(|app| app.card.is_some());
    close_window(&mut screen);
    assert!(screen.app.card.is_none());
    // While an area is chosen it stays, and the shot can still be taken.
    screen.shoot(Job::Area);
    close_window(&mut screen);
    screen.drag(pos2(200.0, 200.0), pos2(500.0, 380.0));
    screen.until(|app| app.card.is_some());
}

#[test]
fn an_effect_changes_with_what_lies_below_it() {
    let mut screen = screen(|prefs| prefs.flip(Task::Draw));
    screen.shoot(Job::Screen);
    screen.until(|app| app.cover.is_some());
    let drag = |screen: &mut Screen, from: (f32, f32), to: (f32, f32)| {
        let place = |(x, y): (f32, f32)| screen.app.cover.as_ref().unwrap().place(&screen.ctx, x, y);
        let (from, to) = (place(from), place(to));
        screen.drag(from, to);
    };
    screen.key(Key::R);
    drag(&mut screen, (400.0, 300.0), (500.0, 400.0));
    // With Ctrl it's a new mark, or else the one below would be moved.
    screen.key(Key::H);
    screen.held = Modifiers::CTRL;
    drag(&mut screen, (380.0, 280.0), (450.0, 420.0));
    screen.held = Modifiers::NONE;
    let seen = |screen: &Screen, x: f32| {
        let mut picture = RgbaImage::new(1280, 720);
        screen.paper.over(&screen.ctx, &mut picture, 1.0);
        let at = screen.app.cover.as_ref().unwrap().place(&screen.ctx, x, 325.0);
        let [r, g, _, _] = picture.get_pixel(at.x as u32, at.y as u32).0;
        (r > 200, g > 150)
    };
    // The line is seen through the highlighter, and moved below it when its other side is pulled.
    let (line, none) = ((true, false), (true, true));
    assert_eq!([400.0, 430.0].map(|x| seen(&screen, x)), [line, none]);
    drag(&mut screen, (500.0, 350.0), (530.0, 350.0));
    assert_eq!([400.0, 430.0].map(|x| seen(&screen, x)), [none, line]);
    screen.held = Modifiers::CTRL;
    screen.key(Key::Z);
    assert_eq!([400.0, 430.0].map(|x| seen(&screen, x)), [line, none]);
}

#[test]
fn on_a_scaled_screen_an_area_starts_at_the_dot_below_the_pointer() {
    let mut screen = screen(|_| {});
    screen.ctx.set_pixels_per_point(1.5);
    screen.shoot(Job::Area);
    screen.drag(pos2(5.0 / 1.5, 100.0 / 1.5), pos2(1279.0 / 1.5, 300.0 / 1.5));
    screen.until(|app| app.card.is_some());
    assert_eq!(screen.app.prefs.last, Some(Box2::new(5, 100, 1280, 301)));
    // And the arrows go one dot at a time.
    screen.shoot(Job::Area);
    screen.point(pos2(20.0 / 1.5, 100.0 / 1.5));
    screen.pc.take();
    screen.key(Key::ArrowRight);
    assert_eq!(screen.pc.take(), [Did::Moved(21, 100)]);
}

#[test]
fn starting_with_windows_is_known_however_the_window_was_opened() {
    let mut screen = screen(|_| {});
    *screen.pc.along.lock().unwrap() = true;
    // Straight into the settings, without the popup.
    screen.window(Section::General);
    assert!(screen.app.along);
    screen.app.flip_along();
    assert!(!screen.app.along && !*screen.pc.along.lock().unwrap());
}

/// Some programs keep one far away, or it was left on a screen that's gone.
#[test]
fn a_window_that_is_on_no_screen_is_not_offered() {
    let mut pc = MadeUp::default();
    let pane = |left, title: &str| snap::machine::Pane { area: Box2::new(left, 100, left + 200, 300), title: title.into(), app: "Made up".into(), part: false };
    pc.grab.picture = RgbaImage::from_pixel(2000, 1400, image::Rgba([40, 40, 40, 255]));
    // The second screen is lower, so there's a corner of the picture that's on neither.
    pc.grab.screens = vec![Box2::new(0, 0, 1000, 700), Box2::new(1000, 700, 2000, 1400)];
    pc.grab.panes = (0..6).map(|at| pane(-40_000 + at, "Far away")).chain([pane(1400, "Between them"), pane(900, "Half there")]).collect();
    (pc.grab.front, pc.grab.pointer) = (None, (500, 360));
    let mut screen = Screen::on(pc, 1.0);
    screen.shoot(Job::Window);
    screen.until(|app| app.card.is_some() || app.cover.is_some());
    assert!(screen.pc.take().contains(&Did::Copied(200, 200)));
    screen.shoot(Job::Area);
    let cover = screen.app.cover.take().unwrap();
    let offered: Vec<_> = screen.app.places(&cover).into_iter().filter(|(icon, ..)| *icon == Icon::Window).collect();
    assert_eq!(offered, [(Icon::Window, "Half there".to_owned(), Box2::new(900, 100, 1100, 300))]);
}

#[test]
fn settings_and_shots_that_cannot_be_read_for_a_moment_are_not_saved_over() {
    let folder = std::env::temp_dir().join(format!("snap-held-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let (settings, list) = (folder.join("settings.json"), folder.join("shots.json"));
    let old = Prefs { dim: 40, number: 57, naming: snap::names::Naming::Number, keys: vec![(Job::Area, None)], jpg_over: 0, ..Default::default() };
    old.save(&settings).unwrap();
    let mut shots = Shots::load(list.clone());
    for name in ["one.png", "two.png"] {
        shots.add(Shot { file: folder.join(name), at: 5, link: "https://i.example/a.png".into(), undo: "imgur:a7".into(), ..Default::default() }).unwrap();
    }
    let release = [hold(&settings), hold(&list)];
    let mut screen = Screen::at(MadeUp::default(), 1.0, folder.clone());
    // Snap goes on with the usual settings, and a shot is taken.
    screen.app.prefs.card_stays = 9;
    screen.shoot(Job::Screen);
    screen.until(|app| app.card.is_some());
    assert_eq!(screen.app.shots.all.len(), 1);
    assert!(settings.is_dir() && list.is_dir());
    for release in release {
        release();
    }
    screen.app.read_later(Duration::ZERO);
    screen.until(|app| !app.unread);
    // What was there is there again, with what's new.
    assert_eq!(screen.app.prefs, Prefs { card_stays: 9, ..old.clone() });
    let names: Vec<String> = screen.app.shots.all.iter().map(Shot::name).collect();
    assert_eq!((names.len(), &names[1..]), (3, &["two.png".to_owned(), "one.png".to_owned()][..]));
    screen.app.keep_prefs();
    screen.app.shots.keep().unwrap();
    assert_eq!(Prefs::load(&settings).unwrap(), Prefs { card_stays: 9, ..old });
    assert!(Shots::load(list).all.iter().filter(|shot| shot.can_undo(9)).count() == 2);
}

#[test]
fn on_a_low_screen_all_of_the_settings_can_be_reached() {
    // 1920 x 1080 at 200%, and an even lower one, both with a taskbar.
    for low in [(960, 492), (900, 391)] {
        let mut screen = screen(|_| {});
        screen.app.room = match low.1 {
            492 => |_| Some((960, 492)),
            _ => |_| Some((900, 391)),
        };
        let low = low.1 as f32;
        for section in [Section::Shots, Section::Capture, Section::Record, Section::After, Section::Link, Section::Files, Section::Keys, Section::General, Section::About] {
            screen.window(section);
            assert_eq!(screen.size(), vec2(WINDOW.x, low));
            let side: Vec<Rect> = ["Shots", "Taking a shot", "Recording", "After a shot", "Link to share", "Files", "Keys", "General", "About"].iter().map(|words| screen.texts.iter().find(|(text, rect)| text == words && rect.left() < 192.0).unwrap_or_else(|| panic!("{words}")).1).collect();
            assert!(side.windows(2).all(|two| two[0].bottom() < two[1].top()) && side[8].bottom() < low - 10.0, "{side:?}");
            // That's in the icon's menu, so that nobody presses it by accident.
            assert!(!screen.texts.iter().any(|(text, _)| text == "Quit"));
            // The last thing on the page is all there once it's scrolled down.
            screen.frame(vec![E::PointerMoved(pos2(500.0, 200.0))]);
            for _ in 0..40 {
                screen.frame(vec![E::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -400.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: egui::Modifiers::NONE }]);
            }
            screen.settle();
            let last = screen.texts.iter().filter(|(_, rect)| rect.left() > 192.0).map(|(_, rect)| rect.bottom()).fold(0.0, f32::max);
            assert!(last < low - 8.0, "{section:?}: {last}");
        }
    }
    // With room for them they're as big as ever.
    let mut screen = screen(|_| {});
    screen.app.room = |_| Some((3840, 2064));
    screen.window(Section::General);
    assert_eq!(screen.size(), WINDOW);
}

#[test]
fn a_setting_that_was_found_can_be_changed_whatever_is_off_above_it() {
    // Sounds are off, and with them the volume, which is on the same page.
    let mut screen = screen(|prefs| prefs.sounds = 0);
    screen.window(Section::After);
    let still = screen.app.prefs.still;
    screen.write("animations");
    screen.settle();
    screen.press("Animations");
    assert_ne!(screen.app.prefs.still, still);
    screen.key(Key::Escape);
    screen.write("volume");
    screen.settle();
    let (before, at) = (screen.app.prefs.loud, screen.place("Volume"));
    screen.click(pos2(at.x + 350.0, at.y));
    assert_eq!(screen.app.prefs.loud, before);
}
