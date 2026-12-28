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
    let mut screen = screen(|prefs| prefs.tasks = Way::Copy.tasks());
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
    let mut screen = screen(|prefs| prefs.tasks = Way::Copy.tasks());
    let earlier = Taken { picture: Arc::new(RgbaImage::new(10, 10)), at: (0, 0), ..Default::default() };
    screen.shoot(Job::Screen);
    screen.until(|app| app.card.is_some());
    screen.app.grant(card::Wish::Save, earlier);
    screen.settle();
    assert_eq!(screen.app.shots.all.len(), 1);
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
