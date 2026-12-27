//! Keys that work everywhere, and what they do.

use serde::{Deserialize, Serialize};

/// What Snap can be asked to do. The first ones are on the page with the keys, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Job { Area, Window, Screen, Everything, Again, Words, Colour, Unpin }

impl Job {
    pub const ALL: [Self; 8] = [Self::Area, Self::Window, Self::Screen, Self::Everything, Self::Again, Self::Words, Self::Colour, Self::Unpin];

    pub fn name(self) -> &'static str {
        match self {
            Self::Area => "Area",
            Self::Window => "Window in front",
            Self::Screen => "This screen",
            Self::Everything => "All screens",
            Self::Again => "Same area again",
            Self::Words => "Copy text",
            Self::Colour => "Pick a colour",
            Self::Unpin => "Take all pins away",
        }
    }
}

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
        let held = [(self.ctrl, "Ctrl"), (self.shift, "Shift"), (self.alt, "Alt"), (self.win, "Win")];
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_called_what_is_printed_on_them() {
        let combo = Combo { ctrl: true, shift: true, ..Combo::just(0x34) };
        assert_eq!(combo.caps(), ["Ctrl", "Shift", "4"]);
        assert_eq!(Combo::just(PRINT).caps(), ["Print Screen"]);
        assert_eq!(Combo::just(0x7B).caps(), ["F12"]);
        assert!(Combo::just(PRINT).is_safe() && combo.is_safe() && !Combo::just(0x41).is_safe() && !Combo { shift: true, ..Combo::just(0x41) }.is_safe());
    }
}
