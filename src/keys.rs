//! Keys that work everywhere, and what they do.

use serde::{Deserialize, Serialize};

/// What Snap can be asked to do. The first ones are on the page with the keys, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Job { Area, Window, Screen, Everything, Again, Film, Gif, Scroll, Words, Colour, Unpin }

impl Job {
    pub const ALL: [Self; 11] =
        [Self::Area, Self::Window, Self::Screen, Self::Everything, Self::Again, Self::Film, Self::Gif, Self::Scroll, Self::Words, Self::Colour, Self::Unpin];
    /// What the capture screen can be about besides a picture.
    pub const REELS: [Self; 3] = [Self::Film, Self::Gif, Self::Scroll];

    /// Whether it goes on for a while instead of being over at once.
    pub fn takes_time(self) -> bool {
        Self::REELS.contains(&self)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Area => "Area",
            Self::Window => "Window in front",
            Self::Screen => "This screen",
            Self::Everything => "All screens",
            Self::Again => "Same area again",
            Self::Film => "Record a video",
            Self::Gif => "Record a GIF",
            Self::Scroll => "Scrolling shot",
            Self::Words => "Copy text",
            Self::Colour => "Pick a colour",
            Self::Unpin => "Take all pins away",
        }
    }
}

/// What they're called on the command line, so that a desktop can put them on keys of its own: `snap area`.
pub const WORDS: [(&str, Job); 11] = [
    ("area", Job::Area), ("window", Job::Window), ("screen", Job::Screen), ("all", Job::Everything), ("again", Job::Again), ("video", Job::Film),
    ("gif", Job::Gif), ("scroll", Job::Scroll), ("text", Job::Words), ("colour", Job::Colour), ("unpin", Job::Unpin),
];

/// A key by Windows' own number, and what's held down with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Combo { pub ctrl: bool, pub shift: bool, pub alt: bool, pub win: bool, pub key: u16 }

pub const PRINT: u16 = 0x2C;
pub const PAGE_UP: u16 = 0x21;

impl Combo {
    pub const fn just(key: u16) -> Self {
        Self { ctrl: false, shift: false, alt: false, win: false, key }
    }

    /// The caps to draw, one for each key.
    pub fn caps(self) -> Vec<String> {
        let held = [(self.ctrl, "Ctrl"), (self.shift, "Shift"), (self.alt, "Alt"), (self.win, popup::here("Win", "Super"))];
        held.into_iter().filter(|(on, _)| *on).map(|(_, name)| name.to_owned()).chain([name(self.key)]).collect()
    }

    /// A letter alone would be gone from every other program.
    pub fn is_safe(self) -> bool {
        self.ctrl || self.alt || self.win || matches!(self.key, PRINT | 0x13 | 0x91 | PAGE_UP..=0x24 | 0x2D | 0x70..=0x87)
    }
}

fn name(key: u16) -> String {
    match key {
        PRINT => "Print Screen".into(),
        0x13 => "Pause".into(),
        0x91 => "Scroll Lock".into(),
        0x20 => "Space".into(),
        PAGE_UP => "Page Up".into(),
        0x22 => "Page Down".into(),
        0x23 => "End".into(),
        0x24 => "Home".into(),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        0x30..=0x39 | 0x41..=0x5A => char::from(key as u8).to_string(),
        0x60..=0x69 => format!("Num {}", key - 0x60),
        0x70..=0x87 => format!("F{}", key - 0x6F),
        0xBA => ";".into(),
        0xBB => "=".into(),
        0xBC => ",".into(),
        0xBD => "-".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        0xC0 => "`".into(),
        0xDB => "[".into(),
        0xDC => "\\".into(),
        0xDD => "]".into(),
        0xDE => "'".into(),
        _ => format!("Key {key}"),
    }
}

/// How it went with a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    Ours,
    /// Another program had it first, and Snap gets it before that one does.
    Before,
    /// Another program has it.
    Taken,
}

/// Which presses are for Snap, out of all that go by. What isn't about one of its keys isn't kept.
pub struct Listener {
    /// By their place in the list.
    all: Vec<(usize, Combo)>,
    /// The key that's down, when it last said so, and whether it's ours.
    down: Option<(u16, u32, bool)>,
}

/// A key that's held down says so again within this many milliseconds. Later than that it's a new press: its end can go by unseen, as
/// when Windows was locked meanwhile.
const HELD: u32 = 2_100;

impl Listener {
    pub fn new(all: Vec<(usize, Combo)>) -> Self {
        Self { all, down: None }
    }

    /// A key goes down, or is still held. What that does, once for each press, and whether it's kept from everyone else.
    pub fn pressed(&mut self, key: u16, at: u32, holding: impl FnOnce() -> Combo) -> (Option<usize>, bool) {
        if !self.all.iter().any(|(_, combo)| combo.key == key) {
            return (None, false);
        }
        // Whoever got its beginning gets the rest, whatever is held with it by now.
        if let Some((was, last, ours)) = &mut self.down
            && *was == key
            && at.wrapping_sub(*last) < HELD
        {
            *last = at;
            return (None, *ours);
        }
        let now = holding();
        let found = self.all.iter().find(|(_, combo)| *combo == now).map(|(at, _)| *at);
        self.down = Some((key, at, found.is_some()));
        (found, found.is_some())
    }

    /// Its end belongs to whoever got its beginning.
    pub fn released(&mut self, key: u16) -> bool {
        self.down.take_if(|(was, ..)| *was == key).is_some_and(|(.., ours)| ours)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UP: Combo = Combo::just(PAGE_UP);
    const CTRL_UP: Combo = Combo { ctrl: true, ..UP };

    #[test]
    fn keys_are_called_what_is_printed_on_them() {
        let combo = Combo { ctrl: true, shift: true, ..Combo::just(0x34) };
        assert_eq!(combo.caps(), ["Ctrl", "Shift", "4"]);
        assert_eq!(Combo::just(PRINT).caps(), ["Print Screen"]);
        assert_eq!(Combo::just(0x7B).caps(), ["F12"]);
        assert!(Combo::just(PRINT).is_safe() && combo.is_safe() && !Combo::just(0x41).is_safe() && !Combo { shift: true, ..Combo::just(0x41) }.is_safe());
    }

    #[test]
    fn a_key_that_is_held_counts_once_and_stays_with_whoever_got_it() {
        let mut keys = Listener::new(vec![(0, CTRL_UP), (1, Combo::just(PRINT))]);
        assert_eq!(keys.pressed(PAGE_UP, 1000, || CTRL_UP), (Some(0), true));
        // Ctrl is let go first: nobody else gets half a press.
        assert_eq!(keys.pressed(PAGE_UP, 1500, || UP), (None, true));
        assert!(keys.released(PAGE_UP) && !keys.released(PAGE_UP));
        // Alone it's for others, also when Ctrl comes later.
        assert_eq!(keys.pressed(PAGE_UP, 2000, || UP), (None, false));
        assert_eq!(keys.pressed(PAGE_UP, 2500, || CTRL_UP), (None, false));
        assert!(!keys.released(PAGE_UP));
        assert_eq!(keys.pressed(0x41, 2600, || unreachable!()), (None, false));
    }

    #[test]
    fn a_press_counts_when_the_end_of_the_last_one_went_unseen() {
        let mut keys = Listener::new(vec![(0, Combo::just(PRINT))]);
        let print = || Combo::just(PRINT);
        assert_eq!(keys.pressed(PRINT, u32::MAX - 100, print), (Some(0), true));
        // The clock starts over after 49 days.
        assert_eq!(keys.pressed(PRINT, 300, print), (None, true));
        assert_eq!(keys.pressed(PRINT, 9_000, print), (Some(0), true));
    }
}
