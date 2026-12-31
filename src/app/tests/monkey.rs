//! Someone who presses anything, in any order, while shots, recordings and links go on on the side. Nothing may fall over, no shot may be
//! lost, and everything has to come to rest again. `MONKEYS=500 cargo test monkey -- --nocapture` for a long one, `MONKEY=<start>
//! MONKEYS=1` for one again.

use super::*;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Small, and the same for the same start.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, below: usize) -> usize {
        (self.0 ^= self.0 << 13, self.0 ^= self.0 >> 7, self.0 ^= self.0 << 17);
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % below.max(1)
    }

    fn one<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.roll(of.len())]
    }

    fn place(&mut self, size: Vec2) -> Pos2 {
        pos2(self.roll(size.x as usize) as f32, self.roll(size.y as usize) as f32)
    }
}

/// Says what was done if it ends badly.
struct Diary(u64, Vec<String>);

impl Drop for Diary {
    fn drop(&mut self) {
        if std::thread::panicking() {
            println!("start {}: {}", self.0, self.1.join(" | "));
        }
    }
}

const SECTIONS: [Section; 9] = [Section::Shots, Section::After, Section::Capture, Section::Record, Section::Link, Section::Files, Section::Keys, Section::General, Section::About];

fn quick_press(screen: &mut Screen, at: Pos2, button: PointerButton) {
    screen.at = at;
    screen.frame(vec![E::PointerMoved(at)]);
    screen.button(button, true);
    screen.button(button, false);
}

/// One of many things someone may do.
fn act(screen: &mut Screen, dice: &mut Dice) -> String {
    let size = screen.size();
    let anywhere = dice.place(size);
    match dice.roll(26) {
        0..=8 => {
            if screen.texts.is_empty() {
                return "nothing to press".into();
            }
            let (word, place) = dice.one(&screen.texts).clone();
            quick_press(screen, place.center(), PointerButton::Primary);
            format!("press {word:?} at {:?}", place.center())
        }
        9..=11 => {
            let button = *dice.one(&[PointerButton::Primary, PointerButton::Primary, PointerButton::Primary, PointerButton::Secondary, PointerButton::Middle]);
            quick_press(screen, anywhere, button);
            format!("{button:?} at {anywhere:?}")
        }
        12..=14 => {
            let to = dice.place(size);
            screen.pull(anywhere, to);
            let extra = dice.roll(5);
            match extra {
                0 => screen.frame(vec![E::PointerGone]),
                1 => screen.key(Key::Escape),
                2 => screen.key(Key::Delete),
                _ => {}
            }
            screen.button(PointerButton::Primary, false);
            format!("drag {anywhere:?} to {to:?}, {extra}")
        }
        15 => {
            let lines = dice.roll(61) as f32 - 30.0;
            screen.frame(vec![E::PointerMoved(anywhere)]);
            screen.frame(vec![E::MouseWheel { source: egui::MouseWheelSource::Wheel, unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, lines), phase: egui::TouchPhase::Move, modifiers: screen.held }]);
            format!("wheel {lines}")
        }
        16..=17 => {
            let key = *dice.one(&[Key::Tab, Key::Enter, Key::Space, Key::Escape, Key::Escape, Key::ArrowDown, Key::ArrowUp, Key::ArrowLeft, Key::ArrowRight, Key::Backspace, Key::Delete, Key::A, Key::C, Key::D, Key::H, Key::Z, Key::Y, Key::M, Key::Num3]);
            screen.held = *dice.one(&[Modifiers::NONE, Modifiers::NONE, Modifiers::CTRL, Modifiers::SHIFT, Modifiers::ALT]);
            for pressed in [true, false] {
                screen.frame(vec![E::Key { key, physical_key: None, pressed, repeat: false, modifiers: screen.held }]);
            }
            let held = std::mem::take(&mut screen.held);
            format!("key {key:?} {held:?}")
        }
        18 => {
            let text = *dice.one(&["22", "-7", "99999999999", "Zoë’s 夜 shot", "", " ", "%y\\..\\%n", "https://", "a very long name that goes on and on and on"]);
            screen.frame(vec![if dice.roll(2) == 0 { E::Text(text.into()) } else { E::Paste(text.into()) }]);
            format!("type {text:?}")
        }
        19 => {
            let menu = dice.roll(3) == 0;
            screen.tell.send(Event::Opened { menu }).unwrap();
            if dice.roll(4) > 0 {
                screen.frame(Vec::new());
            }
            screen.tell.send(Event::Shown).unwrap();
            format!("open, menu {menu}")
        }
        20 => {
            let which = dice.roll(6);
            screen.tell.send(match which {
                0 => Event::Beside,
                1 => Event::Closed,
                2 => Event::Middle,
                3 => Event::Back,
                4 => Event::Due,
                _ => Event::Locked,
            }).unwrap();
            format!("event {which}")
        }
        21 => {
            // Only the popup and the window itself lead there.
            if !screen.app.open || screen.app.cover.is_some() || screen.app.card.is_some() {
                return "nothing".into();
            }
            let section = *dice.one(&SECTIONS);
            screen.app.open_window(section);
            format!("open {section:?}")
        }
        _ => {
            let job = *dice.one(&Job::ALL);
            screen.app.start(job, dice.roll(4) == 0);
            format!("key for {job:?}")
        }
    }
}

fn whole(screen: &Screen, diary: &Diary) {
    let app = &screen.app;
    let last = diary.1.last();
    assert!(app.cover.is_none() || app.card.is_none(), "a card on the capture screen after {last:?}");
    assert!(app.panel.is_none() || app.cover.is_none(), "the settings on the capture screen after {last:?}");
    assert!(app.held.iter().all(Card::waits), "after {last:?}");
}

fn run(start: u64, long: usize) {
    let mut dice = Dice(start.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut diary = Diary(start, Vec::new());
    let mut screen = Screen::new(*dice.one(&[1.0, 1.25, 1.5, 2.0]));
    if dice.roll(2) == 0 {
        screen.app.prefs.tasks = dice.one(&[Way::Ask, Way::Copy, Way::Save]).tasks();
    }
    screen.open(false);
    for _ in 0..long {
        let did = act(&mut screen, &mut dice);
        diary.1.push(did);
        // Sometimes the next one comes before the last has settled.
        if dice.roll(3) == 0 { screen.settle() } else { screen.wait(dice.roll(20) as f32 / 60.0) }
        whole(&screen, &diary);
    }
    diary.1.push("the end".into());
    // Everything's put away, one after the other.
    for _ in 0..40 {
        screen.settle();
        if screen.app.film.is_some() {
            screen.app.end_film();
        } else if screen.app.card.is_some() {
            screen.app.put_card_away();
        } else if screen.app.cover.is_some() || screen.app.panel.is_some() || screen.app.open {
            screen.key(Key::Escape);
        }
    }
    screen.frame(vec![E::PointerGone]);
    std::thread::sleep(Duration::from_millis(100));
    screen.settle();
    screen.wait(6.0);
    let app = &screen.app;
    let left = (app.film.is_some(), app.card.is_some(), app.cover.is_some(), app.panel.as_ref().map(|panel| panel.section), app.open, app.busy.is_some(), app.held.len(), app.cutting.is_some(), app.asking);
    if left != (false, false, false, None, false, false, 0, false, None) || screen.delay < Duration::from_secs(1) {
        diary.1.push(format!("left {left:?}, shows {:?}, again in {:?} because of {:?}", screen.words(), screen.delay, screen.ctx.repaint_causes()));
        panic!("it never rests");
    }
    screen.app.wind_up();
    let saved = Prefs::load(&screen.folder.join("settings.json")).unwrap_or_default();
    assert!(saved == screen.app.prefs || !screen.folder.join("settings.json").exists(), "what's written down is what's shown");
    for shot in screen.app.shots.all.iter().filter(|shot| !shot.gone) {
        assert!(shot.file.exists(), "{:?} is in the list and nowhere else", shot.file);
    }
}

#[test]
fn a_monkey_breaks_nothing() {
    STAYS.store(true, Relaxed);
    let from = |name: &str, usual: u64| std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(usual);
    let (many, first, long) = (from("MONKEYS", 4), from("MONKEY", 1), from("MONKEY_STEPS", 60));
    let next = AtomicU64::new(first);
    let fell = Mutex::new(Vec::new());
    std::thread::scope(|all| {
        for _ in 0..4 {
            all.spawn(|| {
                loop {
                    let start = next.fetch_add(1, Relaxed);
                    if start >= first + many {
                        return;
                    }
                    if std::panic::catch_unwind(|| run(start, long as usize)).is_err() {
                        fell.lock().unwrap().push(start);
                    }
                }
            });
        }
    });
    assert!(fell.lock().unwrap().is_empty(), "these fell, try each with MONKEY=<start> MONKEYS=1: {fell:?}");
}
