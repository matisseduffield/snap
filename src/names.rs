//! What a file is called and which folder it goes in.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The time on the wall.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct When { pub year: u32, pub month: u32, pub day: u32, pub hour: u32, pub minute: u32, pub second: u32 }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sub { None, #[default] Month, Day, App }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Naming { #[default] Date, App, Number, Random }

fn clean(words: &str) -> String {
    let kept: String = words.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).collect();
    let short: String = kept.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(48).collect();
    short.trim_matches([' ', '.']).to_owned()
}

pub fn folder(base: &Path, sub: Sub, when: When, app: &str) -> PathBuf {
    match sub {
        Sub::None => base.to_owned(),
        Sub::Month => base.join(format!("{}-{:02}", when.year, when.month)),
        Sub::Day => base.join(format!("{}-{:02}-{:02}", when.year, when.month, when.day)),
        Sub::App => {
            let app = clean(app);
            base.join(if app.is_empty() { "Desktop".into() } else { app })
        }
    }
}

/// Without its ending. `luck` is any number.
pub fn name(naming: Naming, when: When, app: &str, number: u32, luck: u64) -> String {
    let date = format!("{}-{:02}-{:02} {:02}.{:02}.{:02}", when.year, when.month, when.day, when.hour, when.minute, when.second);
    match naming {
        Naming::Date => format!("Snap {date}"),
        Naming::App => {
            let app = clean(app);
            format!("{} {date}", if app.is_empty() { "Desktop".into() } else { app })
        }
        Naming::Number => format!("Snap {number:04}"),
        Naming::Random => {
            const LETTERS: &[u8] = b"abcdefghjkmnpqrstuvwxyzABCDEFGHJKMNPQRSTUVWXYZ23456789";
            let mut luck = luck | 1;
            (0..10)
                .map(|_| {
                    luck ^= luck << 13;
                    luck ^= luck >> 7;
                    luck ^= luck << 17;
                    char::from(LETTERS[(luck % LETTERS.len() as u64) as usize])
                })
                .collect()
        }
    }
}

/// One that isn't there yet: nothing is ever written over.
pub fn free(folder: &Path, name: &str, ending: &str, is_there: impl Fn(&Path) -> bool) -> PathBuf {
    (1..).map(|n| folder.join(if n == 1 { format!("{name}.{ending}") } else { format!("{name} ({n}).{ending}") })).find(|path| !is_there(path)).expect("there's always another number")
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHEN: When = When { year: 2026, month: 3, day: 7, hour: 9, minute: 5, second: 2 };

    #[test]
    fn names_can_always_be_written_to_disk() {
        assert_eq!(name(Naming::Date, WHEN, "", 1, 1), "Snap 2026-03-07 09.05.02");
        assert_eq!(name(Naming::App, WHEN, "a/b: \"c\"?..", 1, 1), "a b c 2026-03-07 09.05.02");
        assert_eq!(name(Naming::App, WHEN, "", 1, 1), "Desktop 2026-03-07 09.05.02");
        assert_eq!(name(Naming::Number, WHEN, "", 12, 1), "Snap 0012");
        let random = name(Naming::Random, WHEN, "", 1, 88172645463325252);
        assert!(random.len() == 10 && random.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_ne!(random, name(Naming::Random, WHEN, "", 1, 99));
    }

    #[test]
    fn folders_follow_the_calendar_or_the_app() {
        let base = Path::new("shots");
        assert_eq!(folder(base, Sub::Month, WHEN, "x"), base.join("2026-03"));
        assert_eq!(folder(base, Sub::Day, WHEN, "x"), base.join("2026-03-07"));
        assert_eq!(folder(base, Sub::App, WHEN, "..\\..\\Windows"), base.join("Windows"));
        assert_eq!(folder(base, Sub::None, WHEN, "x"), base);
    }

    #[test]
    fn nothing_is_written_over() {
        let there = [Path::new("a").join("x.png"), Path::new("a").join("x (2).png")];
        assert_eq!(free(Path::new("a"), "x", "png", |path| there.iter().any(|other| other == path)), Path::new("a").join("x (3).png"));
    }
}
