//! Pictures of the app without a window, on a made-up desktop.
//!
//! `SNAP_PICTURES=<folder> SNAP_DESK=<png> cargo test pictures -- --ignored` puts one of each scene in that folder.

use snap::share::{Place, custom::Custom, storage::Storage};
use super::tests::Screen;
use super::*;
use machine::{MadeUp, Pane};
use snap::marks::Tool;
use window::Section;

/// What's behind it: the desktop, or a plain wall.
fn save(name: &str, screen: &Screen) {
    let folder = PathBuf::from(std::env::var_os("SNAP_PICTURES").expect("SNAP_PICTURES says where they go"));
    let scale = screen.ctx.pixels_per_point();
    let size = (screen.size() * scale).round();
    let mut picture = RgbaImage::from_pixel(size.x as u32, size.y as u32, image::Rgba([0x3A, 0x55, 0x5E, 255]));
    screen.paper.over(&screen.ctx, &mut picture, scale);
    picture.save(folder.join(format!("{name}.png"))).unwrap();
}

fn desk() -> MadeUp {
    let mut pc = MadeUp::default();
    pc.grab.picture = image::open(std::env::var_os("SNAP_DESK").expect("SNAP_DESK is the desktop")).unwrap().to_rgba8();
    let pane = |left, top, wide, high, title: &str, app: &str| Pane { area: Box2::new(left, top, left + wide, top + high), title: title.into(), app: app.into(), part: false };
    pc.grab.screens = vec![Box2::new(0, 0, 1920, 1080)];
    pc.grab.panes = vec![pane(1270, 190, 500, 400, "Trip notes", "Notes"), pane(150, 92, 1060, 830, "Harbour cabins", "Browser"), pane(0, 0, 1920, 1080, "", "Desktop")];
    pc.grab.pointer = (960, 500);
    pc
}

fn shooting(change: impl FnOnce(&mut Prefs)) -> Screen {
    let mut screen = Screen::on(desk(), 1.0);
    change(&mut screen.app.prefs);
    screen.shoot(Job::Area);
    screen
}

/// A few shots that were taken before.
fn filled(screen: &mut Screen) {
    let desk = &screen.pc.grab.picture;
    let folder = screen.pc.folder.join("Pictures/Snap/2026-12");
    std::fs::create_dir_all(&folder).unwrap();
    let now = 1_798_403_730;
    let parts = [
        (194, 230, 310, 260, "Browser", 40), (1270, 190, 500, 400, "Notes", 420), (194, 620, 990, 270, "Browser", 2700), (150, 92, 1060, 830, "Browser", 9000), (540, 230, 310, 260, "Browser", 22_000),
        (0, 0, 1920, 1080, "Desktop", 90_000), (870, 230, 310, 260, "Browser", 100_000), (1290, 230, 330, 200, "Notes", 190_000), (194, 150, 700, 90, "Browser", 280_000), (1200, 600, 700, 420, "Desktop", 400_000),
    ];
    for (at, (x, y, w, h, app, gone)) in parts.into_iter().enumerate().rev() {
        let file = folder.join(format!("Snap {at}.png"));
        image::imageops::crop_imm(desk, x, y, w, h).to_image().save(&file).unwrap();
        screen.app.shots.add(Shot { file, at: now - gone, wide: w, high: h, app: app.into(), ..Default::default() }).unwrap();
    }
}

#[test]
#[ignore = "only when pictures are wanted"]
fn pictures() {
    std::thread::scope(|s| {
        s.spawn(|| {
            // On a low screen, and one that's only online.
            let mut screen = Screen::on(desk(), 2.0);
            filled(&mut screen);
            screen.app.prefs.link_to = Some(Place::ImgBb);
            screen.app.room = |_| Some((1920, 984));
            let first = &mut screen.app.shots.all[1];
            (first.link, first.undo, first.gone) = ("https://i.example/a.png".into(), "https://example/a".into(), true);
            for section in [Section::Shots, Section::General, Section::About] {
                screen.window(section);
                screen.wait(0.5);
                save(&format!("l low {section:?}"), &screen);
            }
        });
        s.spawn(|| {
            use renew::Stage;
            let mut screen = Screen::on(desk(), 2.0);
            filled(&mut screen);
            screen.open(false);
            for (name, stage) in [("found", Stage::Found), ("getting", Stage::Getting(62)), ("trouble", Stage::Trouble("No internet".into())), ("done", Stage::Done)] {
                super::tests::found(&screen, stage);
                for page in [Page::Main, Page::News] {
                    screen.app.page = page;
                    screen.wait(0.5);
                    save(&format!("update {name} {page:?}"), &screen);
                }
            }
            super::tests::found(&screen, Stage::Quiet);
            screen.app.page = Page::Main;
            screen.wait(0.5);
            save("update later", &screen);
            screen.open(true);
            save("update menu", &screen);
            let mut screen = Screen::on(desk(), 2.0);
            screen.window(Section::About);
            super::tests::found(&screen, Stage::Found);
            screen.wait(0.5);
            save("update about", &screen);
        });
        s.spawn(|| {
            let mut screen = shooting(|_| {});
            screen.point(pos2(1000.0, 560.0));
            save("a1 window", &screen);
            screen.pull(pos2(186.0, 224.0), pos2(1176.0, 560.0));
            save("a2 area", &screen);
        });
        s.spawn(|| {
            let mut screen = shooting(|_| {});
            screen.key(Key::R);
            screen.drag(pos2(186.0, 226.0), pos2(512.0, 486.0));
            screen.key(Key::A);
            screen.drag(pos2(700.0, 590.0), pos2(530.0, 470.0));
            screen.key(Key::T);
            screen.click(pos2(712.0, 580.0));
            screen.write("This one!");
            screen.key(Key::Enter);
            screen.key(Key::N);
            for at in [pos2(560.0, 240.0), pos2(890.0, 240.0)] {
                screen.click(at);
            }
            screen.key(Key::P);
            screen.drag(pos2(1290.0, 370.0), pos2(1500.0, 400.0));
            screen.key(Key::H);
            screen.drag(pos2(1292.0, 312.0), pos2(1560.0, 338.0));
            screen.key(Key::A);
            screen.point(screen.app.tool_for_tests(Tool::Arrow));
            save("b1 drawing", &screen);
            screen.key(Key::Tab);
            screen.pull(pos2(170.0, 130.0), pos2(1200.0, 640.0));
            save("b2 drawn area", &screen);
        });
        s.spawn(|| {
            let mut screen = shooting(|_| {});
            for (at, name) in [("After", "c1 after"), ("Options", "c2 options"), ("Screens", "c3 screens"), ("Colour", "c4 colour"), ("Fill", "c5 fill"), ("Size", "c6 size"), ("Corners", "c7 corners")] {
                if at == "Colour" {
                    screen.key(Key::R);
                }
                screen.click(screen.app.cell_for_tests(at));
                save(name, &screen);
                screen.key(Key::Escape);
            }
        });
        s.spawn(|| {
            let mut screen = shooting(|prefs| prefs.quick = false);
            screen.drag(pos2(186.0, 224.0), pos2(860.0, 560.0));
            save("d1 waiting", &screen);
            let mut screen = Screen::on(desk(), 1.0);
            screen.shoot(Job::Colour);
            screen.point(pos2(330.0, 330.0));
            save("d2 colour", &screen);
        });
        s.spawn(|| {
            let mut screen = shooting(|prefs| prefs.flip(Task::Draw));
            screen.drag(pos2(186.0, 224.0), pos2(1176.0, 560.0));
            screen.until(|app| app.cover.as_ref().is_some_and(|cover| cover.taken.is_some()));
            screen.key(Key::A);
            screen.drag(pos2(700.0, 690.0), pos2(850.0, 560.0));
            screen.point(pos2(900.0, 900.0));
            save("d3 drawing later", &screen);
        });
        s.spawn(|| {
            let mut screen = shooting(|prefs| prefs.flip(Task::Draw));
            screen.drag(pos2(150.0, 92.0), pos2(1210.0, 922.0));
            screen.until(|app| app.cover.as_ref().is_some_and(|cover| cover.taken.is_some()));
            screen.key(Key::A);
            screen.drag(pos2(900.0, 600.0), pos2(780.0, 480.0));
            screen.key(Key::C);
            screen.point(pos2(300.0, 1000.0));
            save("d4 crop", &screen);
            screen.pull(pos2(470.0, 300.0), pos2(1100.0, 640.0));
            save("d5 crop pulled", &screen);
            screen.button(PointerButton::Primary, false);
            screen.click(screen.app.cell_for_tests("Shape(Square)"));
            save("d6 crop square", &screen);
            screen.point(screen.app.cell_for_tests("Shape(Same)"));
            screen.key(Key::Enter);
            screen.point(pos2(300.0, 1000.0));
            save("d7 cropped", &screen);
        });
        s.spawn(|| {
            for (scale, way, name) in [(2.0, snap::prefs::Way::Both, "e1 card"), (2.0, snap::prefs::Way::Ask, "e2 asks")] {
                let mut screen = Screen::on(desk(), scale);
                screen.app.prefs.tasks = way.tasks();
                let picture = image::imageops::crop_imm(&screen.pc.grab.picture, 186, 224, 660, 380).to_image();
                screen.app.carry(Taken { picture: Arc::new(picture), at: (0, 0), app: "Browser".into(), ..Default::default() });
                screen.until(|app| app.card.is_some());
                save(name, &screen);
                screen.point(pos2(110.0, 260.0));
                save(&format!("{name} pointed"), &screen);
            }
            let mut screen = Screen::on(desk(), 2.0);
            screen.app.card = Some(Card::words("Key box is behind the blue door.\nLeft lever first, then the door.".into()));
            screen.settle();
            save("e3 words", &screen);
            screen.app.card = Some(Card::colour([0x7F, 0xB8, 0xA4], "#7FB8A4".into()));
            screen.settle();
            save("e4 colour", &screen);
            screen.app.card = Some(Card::wrong("Couldn’t save: the disk is full".into()));
            screen.settle();
            save("e5 wrong", &screen);
        });
        s.spawn(|| {
            let mut screen = Screen::on(desk(), 2.0);
            screen.open(false);
            save("f0 empty popup", &screen);
            filled(&mut screen);
            screen.settle();
            screen.point(screen.place("Window") - vec2(0.0, 20.0));
            screen.settle();
            save("f1 popup", &screen);
            screen.point(pos2(140.0, 174.0));
            save("f2 pointed", &screen);
            screen.open(true);
            save("f3 menu", &screen);
        });
        s.spawn(|| {
            for (job, name) in [(Job::Film, "i1 video"), (Job::Gif, "i2 gif"), (Job::Scroll, "i3 scroll")] {
                let mut screen = Screen::on(desk(), 1.0);
                screen.app.prefs.film_mic = job == Job::Film;
                screen.shoot(job);
                screen.pull(pos2(186.0, 224.0), pos2(1176.0, 640.0));
                screen.point(pos2(1176.0, 640.0));
                save(name, &screen);
            }
            let mut screen = shooting(|_| {});
            screen.point(screen.app.cell_for_tests("Kind(Film)"));
            save("i0 the way there", &screen);
        });
        s.spawn(|| {
            let mut screen = Screen::on(desk(), 2.0);
            screen.app.prefs.film_mic = true;
            screen.app.prefs.film_wait = 3;
            screen.shoot(Job::Film);
            screen.drag(pos2(93.0, 112.0), pos2(588.0, 320.0));
            save("j1 waits", &screen);
            screen.wait(3.5);
            screen.settle();
            save("j2 records", &screen);
            let right = screen.size().x - ROOM - 7.0 - 78.0 - 5.0;
            let place = |back: f32| pos2(right - 19.0 - back * 36.0, ROOM + 24.0);
            screen.click(place(3.0));
            screen.click(place(1.0));
            save("j3 paused and muted", &screen);
            screen.click(place(0.0));
            save("j4 throws away", &screen);
            screen.app.end_film();
            screen.until(|app| app.card.is_some());
            save("j5 card", &screen);
            screen.point(pos2(140.0, 140.0));
            save("j6 card pointed", &screen);
            let size = screen.size();
            screen.click(pos2(ROOM + 42.0, size.y - ROOM - 22.0));
            screen.until(|app| app.card.as_ref().is_some_and(|card| card.cut.as_ref().is_some_and(|cut| cut.is_all_there_for_tests())));
            screen.wait(0.5);
            save("j7 cutting whole", &screen);
            let place = |screen: &Screen, at: f32| pos2(ROOM + 19.0 + at * (screen.size().x - 2.0 * (ROOM + 19.0)), screen.size().y - ROOM - 83.5);
            let (from, to) = (place(&screen, 0.0) - vec2(5.0, 0.0), place(&screen, 0.17));
            screen.drag(from, to);
            let (from, to) = (place(&screen, 1.0) + vec2(5.0, 0.0), place(&screen, 0.72));
            screen.drag(from, to);
            screen.wait(0.5);
            save("j8 cutting", &screen);
            screen.click(pos2(size.x / 2.0, 100.0));
            screen.wait(0.5);
            save("j9 cutting plays", &screen);
            screen.press("Keep this part");
            screen.until(|app| app.cutting.is_none() && app.card.as_ref().is_some_and(|card| card.cut.is_none()));
            save("jA after cutting", &screen);
            screen.app.put_card_away();
            filled(&mut screen);
            let films: Vec<Shot> = screen.app.shots.all.iter().filter(|shot| shot.is_film()).cloned().collect();
            screen.app.shots.all.retain(|shot| !shot.is_film());
            screen.app.shots.all.splice(1..1, films);
            screen.window(Section::Shots);
            screen.point(pos2(700.0, 500.0));
            save("j7 in the list", &screen);
            screen.app.close();
            screen.app.start(Job::Film, false);
            screen.until(|app| app.cover.is_some());
            screen.drag(pos2(93.0, 112.0), pos2(588.0, 320.0));
            screen.wait(3.5);
            screen.open(false);
            save("j8 popup meanwhile", &screen);
        });
        s.spawn(|| {
            let mut screen = Screen::on(desk(), 2.0);
            screen.app.prefs.link_to = Some(Place::Catbox);
            let picture = image::imageops::crop_imm(&screen.pc.grab.picture, 186, 224, 660, 380).to_image();
            screen.app.carry(Taken { picture: Arc::new(picture), at: (0, 0), app: "Browser".into(), ..Default::default() });
            screen.until(|app| app.card.is_some());
            screen.app.toast = None;
            screen.app.card.as_mut().unwrap().linking = true;
            screen.wait(0.5);
            save("k1 card making a link", &screen);
            screen.app.card.as_ref().unwrap().sent.store(43, std::sync::atomic::Ordering::Relaxed);
            screen.wait(0.1);
            save("k1b card sending", &screen);
            screen.app.card.as_mut().unwrap().linking = false;
            let taken = screen.app.card.as_ref().unwrap().taken.clone();
            screen.app.make_link(taken, How::Asked);
            screen.until(|app| app.card.as_ref().is_some_and(|card| card.done.contains(&"Picture and link copied")));
            screen.wait(0.5);
            save("k2 card with its link", &screen);
            screen.app.put_card_away();
            filled(&mut screen);
            for (at, link) in [(1, "https://i.example/a.png"), (3, "https://i.example/b.png")] {
                let shot = &mut screen.app.shots.all[at];
                (shot.link, shot.undo) = (link.into(), "https://example/away".into());
            }
            screen.window(Section::Shots);
            screen.point(pos2(530.0, 130.0));
            screen.settle();
            save("k3 in the list", &screen);
        });
        s.spawn(|| {
            let mut screen = Screen::on(desk(), 2.0);
            screen.window(Section::General);
            screen.write("card");
            screen.settle();
            screen.wait(0.5);
            save("h1 found", &screen);
            screen.key(Key::Escape);
            screen.app.prefs.cross = true;
            screen.app.prefs.lens_square = true;
            screen.app.prefs.dim = 60;
            screen.window(Section::Capture);
            screen.wait(0.5);
            save("h2 other look", &screen);
        });
        for (at, section) in [Section::Shots, Section::After, Section::Capture, Section::Files, Section::Keys, Section::General, Section::About, Section::Record, Section::Link].into_iter().enumerate() {
            s.spawn(move || {
                let mut screen = Screen::on(desk(), 2.0);
                if section == Section::Shots {
                    screen.window(section);
                    save("g0 no shots", &screen);
                }
                filled(&mut screen);
                if section == Section::Link {
                    let store = Storage { address: "https://made-up.r2.cloudflarestorage.com".into(), bucket: "shots".into(), key: "made0up0key".into(), secret: "made0up0secret".into(), public: "https://pics.example.com".into(), ..Default::default() };
                    screen.window(section);
                    screen.point(pos2(700.0, 520.0));
                    save("k0 nothing yet", &screen);
                            for place in Place::ALL {
                        let desk = screen.app.desk().unwrap();
                        desk.place = place;
                        if place == Place::Storage {
                            desk.now.storage = store.clone();
                        }
                        if place == Place::Custom {
                            screen.app.place_found(Some(Custom::from_file(br#"{"Name": "Mine", "DestinationType": "ImageUploader", "RequestURL": "https://up.example.com/new", "Headers": {"X-Room": "4"}, "Body": "MultipartFormData", "FileFormName": "pic", "URL": "{json:link}"}"#)));
                            screen.app.toast = None;
                        }
                        screen.wait(0.6);
                        save(&format!("k4 {place:?}"), &screen);
                    }
                    screen.app.prefs.link_small = true;
                    screen.app.desk().unwrap().place = Place::Storage;
                    screen.app.use_place();
                    screen.app.toast = None;
                    screen.app.prefs.flip(Task::Link);
                    screen.wait(0.6);
                    save("k5 storage in use", &screen);
                    screen.app.panel.as_mut().unwrap().scroll = 9999.0;
                    screen.wait(1.0);
                    save("k6 storage below", &screen);
                    let desk = screen.app.desk().unwrap();
                    (desk.place, desk.now.imgbb) = (Place::ImgBb, "made0up0key0for0a0picture0only00".into());
                    screen.app.use_place();
                    screen.wait(0.2);
                    screen.app.toast = None;
                }
                screen.window(section);
                screen.settle();
                screen.wait(0.5);
                save(&format!("g{} {section:?}", at + 1), &screen);
                if !matches!(section, Section::Shots | Section::About | Section::Link) {
                            screen.wait(1.0);
                    screen.app.panel.as_mut().unwrap().scroll = 9999.0;
                    screen.wait(1.0);
                    save(&format!("g{} {section:?}, below", at + 1), &screen);
                }
            });
        }
    });
}

/// The card that asks about new versions: `SNAP_PICTURES=<folder> cargo test only_the_question -- --ignored`
#[test]
#[ignore = "only when pictures are wanted"]
fn only_the_question() {
    let mut s = Screen::on(desk(), 2.0);
    filled(&mut s);
    s.app.updates.pretend_new();
    s.open(false);
    save("asks", &s);
    s.app.updates.answer(renew::Answer::Itself);
    s.window(Section::About);
    save("asks about", &s);
}

/// The popup pulled to each of the sizes in SNAP_PULLED, as "304x0 480x500": 0 is as it comes.
#[test]
#[ignore = "only when pictures are wanted"]
fn pulled_pictures() {
    let folder = std::path::PathBuf::from(std::env::var_os("SNAP_PICTURES").expect("SNAP_PICTURES says where they go"));
    let scale = std::env::var("SNAP_SCALE").ok().and_then(|scale| scale.parse().ok()).unwrap_or(2.0);
    let mut s = Screen::on(desk(), scale);
    filled(&mut s);
    s.open(false);
    s.wait(1.0);
    for (at, size) in std::env::var("SNAP_PULLED").unwrap().split_whitespace().enumerate() {
        let some = |text: &str| text.parse::<f32>().ok().filter(|size| *size > 0.0);
        let (wide, high) = size.split_once('x').unwrap();
        pull::pull_to(some(wide), some(high));
        for _ in 0..if at == 0 { 1 } else { 3 } {
            s.wait(if at == 0 { 1.0 } else { 0.0 });
            s.frame(vec![]);
        }
        clear(&s, scale).save(folder.join(format!("p{at:03}.png"))).unwrap();
    }
}

/// On black and on white, and what's between them is how solid it is.
fn clear(screen: &Screen, scale: f32) -> RgbaImage {
    let size = (screen.size() * scale).round();
    let on = |ground: u8| {
        let mut picture = RgbaImage::from_pixel(size.x as u32, size.y as u32, image::Rgba([ground, ground, ground, 255]));
        screen.paper.over(&screen.ctx, &mut picture, scale);
        picture
    };
    let (dark, light) = (on(0), on(255));
    RgbaImage::from_fn(dark.width(), dark.height(), |x, y| {
        let (on, off) = (dark.get_pixel(x, y).0, light.get_pixel(x, y).0);
        let solid = 255 - (off[1] - on[1].min(off[1]));
        let part = |at: usize| if solid == 0 { 0 } else { (u32::from(on[at]) * 255 / u32::from(solid)).min(255) as u8 };
        image::Rgba([part(0), part(1), part(2), solid])
    })
}

#[test]
#[ignore = "only when pictures are wanted"]
fn only_the_card_with_its_link() {
    for (name, asked, other) in [("l1 both", true, false), ("l2 something else was copied", false, true)] {
        let mut screen = Screen::on(desk(), 2.0);
        screen.app.prefs.link_to = Some(Place::Catbox);
        let picture = image::imageops::crop_imm(&screen.pc.grab.picture, 186, 224, 660, 380).to_image();
        screen.app.carry(Taken { picture: Arc::new(picture), at: (0, 0), app: "Browser".into(), ..Default::default() });
        screen.until(|app| app.card.is_some());
        let taken = screen.app.card.as_ref().unwrap().taken.clone();
        if other {
            screen.pc.copy();
        }
        screen.app.make_link(taken, if asked { How::Asked } else { How::After { copied: true } });
        screen.until(|app| app.card.as_ref().is_some_and(|card| card.done.iter().any(|done| done.contains("ink"))));
        screen.wait(0.5);
        save(name, &screen);
    }
}
