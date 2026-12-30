//! What was found in the hunt of 30 December 2026.

use super::*;
use snap::names::Naming;

fn asks() -> Screen {
    let mut screen = screen(|prefs| prefs.tasks = Way::Ask.tasks());
    screen.shoot(Job::Screen);
    screen.until(|app| app.card.is_some());
    screen
}

/// How many shots still wait for an answer.
fn waiting(screen: &Screen) -> usize {
    screen.app.held.len() + usize::from(screen.app.card.as_ref().is_some_and(Card::waits))
}

#[test]
fn a_second_shot_keeps_the_first_that_still_asks() {
    let mut screen = asks();
    screen.app.start(Job::Screen, false);
    screen.until(|app| app.busy.is_none() && app.card.is_some());
    assert_eq!(waiting(&screen), 2);
}

#[test]
fn escape_on_the_second_shot_brings_the_first_back() {
    let mut screen = asks();
    screen.shoot(Job::Area);
    screen.key(Key::Escape);
    screen.settle();
    assert_eq!(waiting(&screen), 1);
    assert!(screen.app.card.is_some());
}

#[test]
fn a_card_that_comes_back_is_uncovered_again() {
    let mut screen = asks();
    screen.app.start(Job::Screen, false);
    screen.until(|app| app.busy.is_none() && app.card.is_some());
    assert!(screen.app.held[0].frames > 3);
    // Its window only comes out of hiding on the third.
    screen.app.put_card_away();
    assert_eq!(screen.app.card.as_ref().unwrap().frames, 0);
}

#[test]
fn an_error_or_a_recording_keeps_the_shot_that_still_asks() {
    let mut screen = asks();
    screen.app.tell_wrong("No internet".into());
    screen.settle();
    assert_eq!(waiting(&screen), 1);
}

#[test]
fn a_recording_that_ends_keeps_the_shot_that_still_asks() {
    let mut screen = screen(|prefs| prefs.tasks = Way::Ask.tasks());
    screen.shoot(Job::Film);
    screen.drag(pos2(200.0, 200.0), pos2(600.0, 420.0));
    screen.until(|app| app.film.is_some());
    screen.app.start(Job::Screen, false);
    screen.until(|app| app.card.is_some());
    assert_eq!(waiting(&screen), 1);
    screen.app.end_film();
    screen.until(|app| app.film.is_none());
    screen.settle();
    assert_eq!(waiting(&screen), 1);
}

#[test]
fn numbers_go_up_from_the_card_too() {
    let mut screen = asks();
    screen.app.prefs.naming = Naming::Number;
    for many in 1..=3 {
        let taken = screen.app.card.as_ref().unwrap().taken.clone();
        let taken = Taken { saved: None, ..taken };
        screen.app.grant(card::Wish::Save, taken);
        screen.until(|app| app.shots.all.len() == many);
    }
    let names: Vec<String> = screen.app.shots.all.iter().rev().map(|shot| shot.file.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["Snap 0001.png", "Snap 0002.png", "Snap 0003.png"]);
}

#[test]
fn the_window_does_not_come_back_over_the_next_shot() {
    let mut screen = screen(|_| {});
    screen.window(Section::Files);
    screen.shoot(Job::Area);
    assert!(screen.app.cover.is_some());
    // The shot before this one is done only now.
    let taken = Taken { picture: Arc::new(screen.pc.grab.picture.clone()), at: (0, 0), ..Default::default() };
    screen.app.carried(taken, Done { copied: true, ..Default::default() }, true);
    screen.settle();
    assert!(screen.app.cover.is_some() && screen.app.panel.is_none() && !screen.app.open);
    screen.key(Key::Escape);
    screen.settle();
    assert!(screen.app.panel.is_some() && screen.app.open);
}

#[test]
fn two_shots_in_a_row_with_the_window_open_are_both_taken() {
    let mut screen = screen(|_| {});
    screen.window(Section::Files);
    screen.app.start(Job::Screen, false);
    while screen.app.busy.is_some() {
        screen.app.take_events();
        std::thread::yield_now();
    }
    // Saving the first one goes on. The key's pressed again.
    screen.app.start(Job::Area, false);
    screen.settle();
    screen.settle();
    assert!(screen.app.cover.is_some(), "the second was never shown: open {} {:?}", screen.app.open, screen.words());
    assert!(!screen.app.open);
}

#[test]
fn a_file_that_was_saved_over_shows_its_new_picture() {
    let mut screen = screen(|prefs| prefs.tasks = vec![Task::SaveAs]);
    screen.shoot(Job::Screen);
    screen.until(|app| app.shots.all.len() == 1);
    let file = screen.app.shots.all[0].file.clone();
    screen.app.thumb(&file);
    screen.until(|app| app.thumbs.get(&file).is_some_and(|(there, _)| there.is_some()));
    let before = screen.app.thumb(&file).unwrap().resolution();
    screen.shoot(Job::Area);
    screen.drag(pos2(200.0, 200.0), pos2(260.0, 500.0));
    screen.until(|app| app.shots.all[0].wide == 61);
    screen.app.thumb(&file);
    screen.until(|app| app.thumbs.get(&file).is_some_and(|(there, _)| there.is_some()));
    let after = screen.app.thumb(&file).unwrap().resolution();
    assert_ne!(before, after, "the old small picture of {file:?} is still there");
}

#[test]
fn shadow_does_what_it_shows_on_a_mark_that_is_chosen() {
    let mut screen = screen(|_| {});
    screen.shoot(Job::Area);
    screen.key(Key::R);
    screen.drag(pos2(300.0, 250.0), pos2(400.0, 330.0));
    let shadow = |screen: &Screen, at: usize| screen.app.cover.as_ref().unwrap().marks()[at].style.shadow;
    let first = shadow(&screen, 0);
    // Nothing chosen: only the next one is to be different.
    screen.key(Key::Tab);
    screen.key(Key::Tab);
    screen.click(screen.app.cell_for_tests("Shadow"));
    screen.drag(pos2(600.0, 250.0), pos2(700.0, 330.0));
    let two = [shadow(&screen, 0), shadow(&screen, 1)];
    assert_eq!(two, [first, !first], "set up");
    screen.click(pos2(300.0, 290.0));
    let tool = screen.app.prefs.style(Tool::Square).shadow;
    screen.click(screen.app.cell_for_tests("Shadow"));
    let (now, mark) = (screen.app.prefs.style(Tool::Square).shadow, shadow(&screen, 0));
    assert_eq!(now, mark, "the button was {tool}, says {now} now and the mark is {mark}");
}

#[test]
fn a_click_on_a_mark_is_nothing_to_undo() {
    let mut screen = screen(|_| {});
    screen.shoot(Job::Area);
    screen.key(Key::R);
    screen.drag(pos2(300.0, 250.0), pos2(400.0, 330.0));
    screen.drag(pos2(600.0, 250.0), pos2(700.0, 330.0));
    let many = |screen: &Screen| screen.app.cover.as_ref().unwrap().marks().len();
    screen.click(pos2(300.0, 290.0));
    screen.held = Modifiers::CTRL;
    screen.key(Key::Z);
    let undone = many(&screen);
    screen.held = Modifiers::NONE;
    screen.click(pos2(300.0, 290.0));
    screen.held = Modifiers::CTRL;
    screen.key(Key::Y);
    assert_eq!((undone, many(&screen)), (1, 2));
}

#[test]
fn deleting_a_mark_that_is_dragged_leaves_the_next_alone() {
    let mut screen = screen(|_| {});
    screen.shoot(Job::Area);
    screen.key(Key::R);
    screen.drag(pos2(300.0, 250.0), pos2(400.0, 330.0));
    screen.drag(pos2(600.0, 250.0), pos2(700.0, 330.0));
    let was = screen.app.cover.as_ref().unwrap().marks()[1].from;
    screen.pull(pos2(300.0, 290.0), pos2(320.0, 290.0));
    screen.key(Key::Delete);
    screen.at = pos2(360.0, 330.0);
    screen.frame(vec![E::PointerMoved(screen.at)]);
    screen.button(PointerButton::Primary, false);
    let marks = screen.app.cover.as_ref().unwrap().marks().to_vec();
    assert_eq!((marks.len(), marks[0].from), (1, was));
}

#[test]
fn quitting_keeps_a_shot_that_was_only_just_taken() {
    let mut screen = screen(|_| {});
    let grab = Arc::new(screen.pc.grab.clone());
    screen.app.cut_out(Job::Screen, grab, Cut::Square(Box2::new(0, 0, 1280, 720)), Vec::new());
    screen.app.wind_up();
    assert_eq!(Shots::load(screen.folder.join("shots.json")).all.len(), 1);
}

#[test]
fn quitting_keeps_a_scrolling_shot() {
    let mut pc = MadeUp::default();
    let mut dice = 7_u32;
    let blocks: Vec<u8> = (0..160 * 2600).map(|_| {
        dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (dice >> 24) as u8
    }).collect();
    let page = RgbaImage::from_fn(1280, 12000, |x, y| {
        let shade = blocks[(y / 8 * 160 + x / 8) as usize];
        image::Rgba([shade, shade, 200, 255])
    });
    pc.page = Some((page, Mutex::new(0)));
    let mut screen = Screen::on(pc, 1.0);
    screen.shoot(Job::Scroll);
    screen.key(Key::Space);
    let mut high = 0_u32;
    for _ in 0..5000 {
        screen.frame(Vec::new());
        high = screen.words().iter().find_map(|words| words.strip_suffix(" high")?.parse().ok()).unwrap_or(high);
        if high > 1500 {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(high > 1500 && screen.app.film.is_some(), "set up: {high}");
    screen.app.wind_up();
    assert_eq!(Shots::load(screen.folder.join("shots.json")).all.len(), 1);
}

#[test]
fn a_right_click_on_the_icon_while_the_settings_are_open_brings_the_menu() {
    let mut screen = screen(|_| {});
    screen.app.open_window(window::Section::General);
    screen.settle();
    assert!(screen.app.panel.is_some() && !screen.has("Quit Snap"));
    screen.open(true);
    assert!(screen.app.panel.is_none() && screen.has("Quit Snap"));
}
