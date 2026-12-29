//! Videos, GIFs and scrolling shots, from the key to the card.

use super::*;
use snap::film::Reel;

/// Drags out an area to record, and waits until it's running.
fn filming(job: Job, change: impl FnOnce(&mut Prefs)) -> Screen {
    let mut screen = screen(change);
    screen.shoot(job);
    screen.drag(pos2(200.0, 200.0), pos2(600.0, 420.0));
    screen.until(|app| app.film.is_some());
    screen
}

fn until_done(screen: &mut Screen) {
    screen.until(|app| app.film.is_none() && app.card.is_some());
}

fn asked(did: &[Did]) -> snap::film::Wanted {
    did.iter().find_map(|did| if let Did::Filmed(wanted) = did { Some(wanted.clone()) } else { None }).expect("nothing was recorded")
}

#[test]
fn a_video_is_recorded_from_the_key_to_the_card() {
    let mut screen = filming(Job::Film, |_| {});
    assert!(screen.has("0:07") && screen.has("Stop") && screen.app.cover.is_none(), "{:?}", screen.words());
    screen.press("Stop");
    until_done(&mut screen);
    let did = screen.pc.take();
    let wanted = asked(&did);
    assert_eq!((wanted.reel, wanted.area, wanted.rate, wanted.sound, wanted.mic), (Reel::Video, Box2::new(200, 200, 601, 421), 30, true, false));
    // It's a file like any other: on the clipboard, in the list, and with a small picture of its own.
    let shot = screen.app.shots.all[0].clone();
    assert!(did.contains(&Did::CopiedFile(shot.file.clone())) && did.contains(&Did::Edged(Some(wanted.area))) );
    assert!(shot.file.exists() && shot.long == 7 && shot.app == "Browser" && shot.file.extension().unwrap() == "mp4");
    assert!(image::open(shot.still.as_ref().unwrap()).unwrap().width() > 100);
    assert!(screen.has("Copied, Saved") && screen.has("0:07  ·  1 KB"), "{:?}", screen.words());
    assert_eq!(did.iter().rfind(|did| matches!(did, Did::Edged(_))), Some(&Did::Edged(None)));
}

#[test]
fn a_gif_has_its_own_settings_and_no_sound() {
    let mut screen = filming(Job::Gif, |prefs| (prefs.gif_rate, prefs.gif_scale, prefs.film_mic) = (20, 50, true));
    screen.app.start(Job::Gif, false);
    until_done(&mut screen);
    let wanted = asked(&screen.pc.take());
    assert_eq!((wanted.reel, wanted.rate, wanted.scale, wanted.sound, wanted.mic), (Reel::Gif, 20, 50, false, false));
    assert_eq!(wanted.to.extension().unwrap(), "gif");
}

#[test]
fn the_bar_goes_from_a_picture_to_a_video_and_says_what_is_on_it() {
    let mut pc = MadeUp::default();
    pc.grab.picture = RgbaImage::from_pixel(1920, 1080, image::Rgba([90, 120, 150, 255]));
    pc.grab.screens = vec![Box2::new(0, 0, 1920, 1080)];
    let mut screen = Screen::on(pc, 1.0);
    screen.shoot(Job::Area);
    screen.click(screen.app.cell_for_tests("Kind(Film)"));
    screen.click(screen.app.cell_for_tests("Hears"));
    screen.click(screen.app.cell_for_tests("Mic"));
    screen.click(screen.app.cell_for_tests("Rate"));
    screen.click(screen.app.cell_for_tests("Wait"));
    assert!(screen.has("60 fps") && screen.has("3 s"), "{:?}", screen.words());
    // Letters and the middle button are for drawing, and there's nothing to draw on.
    screen.key(Key::R);
    screen.key(Key::Tab);
    assert_eq!(screen.app.cover.as_ref().unwrap().tool(), Tool::Area);
    screen.click(pos2(600.0, 300.0));
    assert!(screen.has("Cancel") && screen.has("3"), "{:?}", screen.words());
    screen.until(|app| app.film.is_some());
    screen.wait(3.2);
    screen.until(|app| app.film.is_some());
    let wanted = asked(&screen.pc.take());
    assert_eq!((wanted.area, wanted.rate, wanted.sound, wanted.mic), (Box2::new(160, 140, 1120, 610), 60, false, true));
    // While it runs there's no way to begin another, and afterwards there is.
    screen.app.start(Job::Area, false);
    screen.until(|app| app.cover.is_some());
    assert!(!screen.app.bar_has_for_tests("Kind(Gif)"));
    screen.key(Key::Escape);
    screen.app.end_film();
    until_done(&mut screen);
    screen.shoot(Job::Gif);
    screen.click(screen.app.cell_for_tests("Kind(Area)"));
    screen.key(Key::R);
    assert_eq!(screen.app.cover.as_ref().unwrap().tool(), Tool::Square);
}

#[test]
fn an_area_that_waits_is_kept_when_it_becomes_something_else() {
    let mut screen = screen(|prefs| prefs.quick = false);
    screen.shoot(Job::Gif);
    screen.drag(pos2(200.0, 200.0), pos2(600.0, 420.0));
    screen.click(screen.app.cell_for_tests("Kind(Film)"));
    screen.press("Start");
    screen.until(|app| app.film.is_some());
    assert_eq!(asked(&screen.pc.take()).area, Box2::new(200, 200, 601, 421));
}

#[test]
fn it_pauses_mutes_and_asks_before_it_throws_away() {
    let mut screen = filming(Job::Film, |prefs| prefs.film_mic = true);
    // From the right: the bin, the microphone, the sound and the pause.
    let right = screen.size().x - ROOM - 7.0 - 78.0 - 5.0;
    let place = |back: f32| pos2(right - 2.0 - 17.0 - back * 36.0, ROOM + 24.0);
    screen.pc.take();
    screen.click(place(3.0));
    screen.click(place(1.0));
    screen.click(place(2.0));
    screen.click(place(3.0));
    let did: Vec<Did> = screen.pc.take().into_iter().filter(|did| !matches!(did, Did::Edged(_))).collect();
    assert_eq!(did, [Did::Paused(true), Did::Listened(true, false), Did::Listened(false, false), Did::Paused(false)]);
    screen.click(place(0.0));
    assert!(screen.app.film.is_some());
    screen.click(place(0.0));
    assert!(screen.app.film.is_none() && screen.app.shots.all.is_empty() && screen.pc.take().ends_with(&[Did::Edged(None)]));
}

#[test]
fn an_ordinary_shot_can_be_taken_meanwhile() {
    let mut screen = filming(Job::Film, |_| {});
    screen.app.start(Job::Screen, false);
    screen.until(|app| app.card.is_some());
    assert!(screen.app.film.is_some() && screen.pc.take().contains(&Did::Copied(1280, 720)));
    screen.app.put_card_away();
    screen.settle();
    assert!(screen.has("Stop"));
    // From the capture screen as well, and there it can't be begun a second time.
    screen.shoot(Job::Area);
    assert!(screen.app.cover.is_some());
    screen.key(Key::Escape);
    assert!(screen.app.film.is_some() && screen.has("Stop"), "{:?}", screen.words());
}

#[test]
fn the_icon_the_key_and_the_popup_all_stop_it() {
    for way in 0..3 {
        let mut screen = filming(Job::Film, |_| {});
        match way {
            0 => {
                screen.tell.send(Event::Opened { menu: false }).unwrap();
                screen.settle();
            }
            1 => screen.app.start(Job::Film, false),
            _ => {
                screen.open(true);
                screen.app.page = Page::Main;
                screen.settle();
                screen.press("Stop");
            }
        }
        until_done(&mut screen);
        assert!(!screen.app.open && screen.app.shots.all.len() == 1, "{way}");
    }
}

#[test]
fn it_stops_by_itself_and_is_kept_when_the_app_quits() {
    let mut screen = filming(Job::Film, |_| {});
    screen.app.finish_film();
    screen.app.finish();
    assert!(screen.app.film.is_none() && screen.app.shots.all[0].file.exists());
    // The made-up one is always seven seconds.
    let mut screen = filming(Job::Film, |prefs| prefs.film_most = 1);
    screen.settle();
    assert!(screen.app.film.is_some());
}

#[test]
fn one_that_was_called_off_before_it_began_leaves_nothing() {
    let mut screen = filming(Job::Film, |prefs| prefs.film_wait = 5);
    screen.press("Cancel");
    screen.wait(6.0);
    assert!(screen.app.film.is_none() && screen.app.card.is_none() && !screen.pc.take().iter().any(|did| matches!(did, Did::Filmed(_))));
}

#[test]
fn a_recording_in_the_list_is_played_copied_and_thrown_away() {
    let mut screen = filming(Job::Film, |_| {});
    screen.app.end_film();
    until_done(&mut screen);
    let shot = screen.app.shots.all[0].clone();
    screen.app.put_card_away();
    screen.window(Section::Shots);
    assert!(screen.has("0:07"));
    screen.pc.take();
    screen.app.grant_shot(card::Wish::Play, &shot);
    screen.app.grant_shot(card::Wish::Copy, &shot);
    assert_eq!(screen.pc.take(), [Did::Opened(shot.file.clone()), Did::CopiedFile(shot.file.clone())]);
    screen.app.grant_shot(card::Wish::Bin, &shot);
    assert!(screen.app.shots.all.is_empty() && !shot.still.unwrap().exists());
}

#[test]
fn a_long_page_becomes_one_picture() {
    let mut pc = MadeUp::default();
    let mut dice = 7_u32;
    let blocks: Vec<u8> = (0..160 * 260).map(|_| {
        dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (dice >> 24) as u8
    }).collect();
    let page = RgbaImage::from_fn(1280, 2080, |x, y| {
        let shade = blocks[(y / 8 * 160 + x / 8) as usize];
        image::Rgba([shade, shade, 200, 255])
    });
    pc.page = Some((page, Mutex::new(0)));
    let mut screen = Screen::on(pc, 1.0);
    screen.shoot(Job::Scroll);
    screen.key(Key::Space);
    screen.until(|app| app.film.is_some());
    assert!(screen.has("Stop") && !screen.has("0:07"));
    screen.until(|app| app.film.is_none());
    screen.until(|app| app.card.is_some());
    assert_eq!(screen.saved().dimensions(), (1280, 2080));
    assert!(!screen.app.shots.all[0].is_film());
}

#[test]
fn its_settings_are_found_by_other_words() {
    let mut screen = screen(|_| {});
    screen.window(Section::Record);
    assert!(screen.has("What the PC plays") && screen.has("Microphone"));
    screen.write("fps");
    screen.settle();
    assert!(screen.has("Frames a second") && !screen.has("Microphone"));
}

#[test]
fn two_clicks_take_the_area_that_waits() {
    let mut screen = screen(|prefs| prefs.quick = false);
    screen.shoot(Job::Area);
    screen.drag(pos2(200.0, 200.0), pos2(600.0, 420.0));
    screen.point(pos2(400.0, 300.0));
    for pressed in [true, false, true, false] {
        screen.button(PointerButton::Primary, pressed);
    }
    screen.until(|app| app.card.is_some());
    assert_eq!(screen.saved().dimensions(), (401, 221));
}

#[test]
fn a_recording_is_kept_when_something_else_stops_snap() {
    let mut screen = filming(Job::Film, |_| {});
    let (done, over) = mpsc::channel();
    screen.app.tell.send(News::Leave(done)).unwrap();
    screen.app.take_events();
    // From here on it may be gone at any moment.
    assert!(over.try_recv().is_ok());
    let again = Shots::load(screen.folder.join("shots.json"));
    assert!(again.all.len() == 1 && again.all[0].is_film() && again.all[0].file.exists());
    // The same for a shot that's still being drawn on.
    let mut screen = super::screen(|prefs| prefs.flip(Task::Draw));
    screen.shoot(Job::Screen);
    screen.until(|app| app.cover.as_ref().is_some_and(|cover| cover.taken.is_some()));
    let (done, over) = mpsc::channel();
    screen.app.tell.send(News::Leave(done)).unwrap();
    screen.app.take_events();
    assert!(over.try_recv().is_ok() && Shots::load(screen.folder.join("shots.json")).all.len() == 1);
}

/// A video that's done, with the scissors pressed.
fn cutting(job: Job, change: impl FnOnce(&mut Prefs)) -> (Screen, Shot) {
    let mut screen = filming(job, change);
    screen.app.end_film();
    until_done(&mut screen);
    let shot = screen.app.shots.all[0].clone();
    screen.pc.take();
    // The first of the four under the picture.
    let size = screen.size();
    screen.click(pos2(ROOM + 8.0 + 34.0, size.y - ROOM - 22.0));
    screen.until(|app| app.card.as_ref().is_some_and(|card| card.cut.as_ref().is_some_and(|cut| cut.part[1] == 7.0)));
    (screen, shot)
}

fn part(screen: &Screen) -> Option<[f64; 2]> {
    screen.app.card.as_ref()?.cut.as_ref().map(|cut| cut.part)
}

/// Where that second is on the strip.
fn second(screen: &Screen, at: f64) -> Pos2 {
    let (left, wide) = (ROOM + 8.0 + 11.0, screen.size().x - 2.0 * (ROOM + 8.0 + 11.0));
    pos2(left + (at / 7.0) as f32 * wide, screen.size().y - ROOM - 12.0 - 36.0 - 12.0 - 23.5)
}

#[test]
fn a_recording_is_cut_and_the_whole_one_goes_to_the_bin() {
    for job in [Job::Film, Job::Gif] {
        let (mut screen, shot) = cutting(job, |_| {});
        assert!(screen.has("Cancel") && screen.has("Keep this part") && screen.has("0:07") && !screen.has("Copied, Saved"), "{:?}", screen.words());
        // As long as nothing's left out there's nothing to do.
        screen.press("Keep this part");
        assert!(screen.app.cutting.is_none() && part(&screen) == Some([0.0, 7.0]));
        let (from, to) = (second(&screen, 0.0) - vec2(5.0, 0.0), second(&screen, 7.0) + vec2(5.0, 0.0));
        screen.drag(from, second(&screen, 2.0) - vec2(5.0, 0.0));
        screen.drag(to, second(&screen, 5.0) + vec2(5.0, 0.0));
        let now = part(&screen).unwrap();
        assert!((now[0] - 2.0).abs() < 0.02 && (now[1] - 5.0).abs() < 0.02, "{now:?}");
        assert!(screen.has("0:03"));
        screen.press("Keep this part");
        screen.until(|app| app.cutting.is_none() && app.shots.all.len() == 1);
        let new = screen.app.shots.all[0].clone();
        assert!(!shot.file.exists() && new.file.exists() && new.long == 3 && new.app == shot.app && new.still.as_ref().unwrap().exists());
        assert_eq!(new.file.file_stem().unwrap().to_string_lossy(), format!("{} cut", shot.file.file_stem().unwrap().to_string_lossy()));
        assert_eq!(new.file.extension(), shot.file.extension());
        let kept: u64 = std::fs::read_to_string(&new.file).unwrap()[4..].parse().unwrap();
        assert!(kept.abs_diff(3000) < 30, "{kept}");
        // It takes the place of the whole one on the clipboard as well, and the card is an ordinary one again.
        let did = screen.pc.take();
        assert!(did.contains(&Did::CopiedFile(new.file.clone())) && did.contains(&Did::Binned(shot.file.clone())));
        assert!(screen.has("Copied, Saved") && part(&screen).is_none() && screen.app.card.as_ref().unwrap().taken.saved == Some(new.file));
        assert_eq!(std::fs::read_dir(shot.file.parent().unwrap()).unwrap().count(), 1, "nothing else is left lying about");
    }
}

#[test]
fn the_ends_never_pass_each_other_and_cancel_leaves_everything_as_it_was() {
    let (mut screen, shot) = cutting(Job::Film, |_| {});
    let grip = |screen: &Screen, end: usize| { let at = part(screen).unwrap()[end]; second(screen, at) + vec2(if end == 0 { -5.0 } else { 5.0 }, 0.0) };
    let (from, far) = (grip(&screen, 0), second(&screen, 9.0));
    screen.drag(from, far);
    assert_eq!(part(&screen), Some([6.5, 7.0]));
    let (from, far) = (grip(&screen, 1), second(&screen, -3.0));
    screen.drag(from, far);
    assert_eq!(part(&screen), Some([6.5, 7.0]));
    let (from, far) = (grip(&screen, 0), second(&screen, -3.0));
    screen.drag(from, far);
    let (from, far) = (grip(&screen, 1), second(&screen, -3.0));
    screen.drag(from, far);
    assert_eq!(part(&screen), Some([0.0, 0.5]));
    // It waits for as long as it takes.
    screen.point(pos2(2.0, 2.0));
    screen.wait(30.0);
    assert!(part(&screen).is_some());
    screen.press("Cancel");
    assert!(part(&screen).is_none() && screen.has("Copied, Saved") && screen.app.shots.all == [shot.clone()] && shot.file.exists());
    // Escape goes back one step at a time.
    let size = screen.size();
    screen.click(pos2(ROOM + 42.0, size.y - ROOM - 22.0));
    assert!(part(&screen).is_some());
    screen.key(Key::Escape);
    assert!(part(&screen).is_none() && screen.app.card.is_some());
    screen.key(Key::Escape);
    assert!(screen.app.card.is_none());
}

#[test]
fn the_part_is_played_and_stops_by_itself() {
    let (mut screen, _) = cutting(Job::Film, |_| {});
    let from = second(&screen, 7.0) + vec2(5.0, 0.0);
    let to = second(&screen, 0.6);
    screen.drag(from, to);
    let middle = pos2(screen.size().x / 2.0, ROOM + 60.0);
    screen.click(middle);
    screen.until(|app| app.card.as_ref().unwrap().cut.as_ref().unwrap().is_playing_for_tests().is_some_and(|at| at > 0.1));
    screen.until(|app| app.card.as_ref().unwrap().cut.as_ref().unwrap().is_playing_for_tests().is_none());
    // Nothing moves any more, so nothing is drawn any more either.
    screen.point(pos2(2.0, 2.0));
    screen.wait(1.0);
    assert!(screen.delay > Duration::from_secs(1), "{:?}", screen.delay);
}

#[test]
fn when_the_app_stops_halfway_the_whole_one_is_still_there() {
    let (mut screen, shot) = cutting(Job::Film, |_| {});
    let from = second(&screen, 0.0) - vec2(5.0, 0.0);
    let to = second(&screen, 3.0);
    screen.drag(from, to);
    let at = screen.place("Keep this part");
    screen.point(at);
    screen.button(PointerButton::Primary, true);
    screen.button(PointerButton::Primary, false);
    screen.app.finish();
    // It was either done by then, or nothing of it is left.
    let files: Vec<_> = std::fs::read_dir(shot.file.parent().unwrap()).unwrap().map(|file| file.unwrap().path()).collect();
    assert!(!files.is_empty() && files.iter().all(|file| file.extension().unwrap() == "mp4"), "{files:?}");
    assert!(shot.file.exists() || files.iter().any(|file| file.to_string_lossy().contains(" cut")));
}

#[test]
fn one_that_cant_be_read_says_so_and_stays() {
    let mut screen = filming(Job::Film, |_| {});
    screen.app.end_film();
    until_done(&mut screen);
    let file = screen.app.shots.all[0].file.clone();
    std::fs::remove_file(&file).unwrap();
    screen.app.begin_cut();
    screen.until(|app| app.card.as_ref().is_some_and(|card| card.cut.is_none()));
    assert!(screen.app.card.is_some() && screen.app.toast.is_some());
}
