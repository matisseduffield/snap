//! Pictures of the app without a window, on a made-up desktop.
//!
//! `SNAP_PICTURES=<folder> SNAP_DESK=<png> cargo test pictures -- --ignored` puts one of each scene in that folder.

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
        screen.app.shots.add(Shot { file, at: now - gone, wide: w, high: h, app: app.into(), words: String::new() }).unwrap();
    }
}

#[test]
#[ignore = "only when pictures are wanted"]
fn pictures() {
    std::thread::scope(|s| {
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
            for (scale, way, name) in [(2.0, snap::prefs::Way::Both, "e1 card"), (2.0, snap::prefs::Way::Ask, "e2 asks")] {
                let mut screen = Screen::on(desk(), scale);
                screen.app.prefs.tasks = way.tasks();
                let picture = image::imageops::crop_imm(&screen.pc.grab.picture, 186, 224, 660, 380).to_image();
                screen.app.carry(Taken { picture: Arc::new(picture), at: (0, 0), app: "Browser".into(), saved: None, game: false });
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
        for (at, section) in [Section::Shots, Section::After, Section::Capture, Section::Files, Section::Keys, Section::General, Section::About].into_iter().enumerate() {
            s.spawn(move || {
                let mut screen = Screen::on(desk(), 2.0);
                if section == Section::Shots {
                    screen.window(section);
                    save("g0 no shots", &screen);
                }
                filled(&mut screen);
                screen.window(section);
                screen.settle();
                screen.wait(0.5);
                save(&format!("g{} {section:?}", at + 1), &screen);
                if !matches!(section, Section::Shots | Section::About) {
                    screen.app.prefs.advanced = true;
                    screen.wait(1.0);
                    screen.app.panel.as_mut().unwrap().scroll = 9999.0;
                    screen.wait(1.0);
                    save(&format!("g{} {section:?} advanced", at + 1), &screen);
                }
            });
        }
    });
}
