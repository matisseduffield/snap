//! What's remembered between two starts.

use crate::{
    disk,
    keys::{Combo, Job, PAGE_UP, PRINT},
    marks::{Box2, Style, Tool},
    names::{Naming, Sub},
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::{Path, PathBuf}};

/// What happens with a shot once it's taken. Any of them can be on together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Task { Draw, Copy, Save, SaveAs, Pin, Words, Path, Show, Card }

impl Task {
    pub const ALL: [Self; 9] = [Self::Draw, Self::Copy, Self::Save, Self::SaveAs, Self::Pin, Self::Words, Self::Path, Self::Show, Self::Card];

    pub fn name(self) -> &'static str {
        match self {
            Self::Draw => "Draw on it first",
            Self::Copy => "Copy it",
            Self::Save => "Save in the folder",
            Self::SaveAs => "Ask where to save",
            Self::Pin => "Pin it on top",
            Self::Words => "Copy its text",
            Self::Path => "Copy where it’s saved",
            Self::Show => "Show it in its folder",
            Self::Card => "Show a small card",
        }
    }
}

pub const HELP_FIRST: u8 = 5;
pub const HELP_ALWAYS: u8 = 255;

/// Where a shot goes. What else happens with it is apart from this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way { Copy, Save, Both, Ask }

impl Way {
    pub fn tasks(self) -> Vec<Task> {
        match self {
            Self::Copy => vec![Task::Copy, Task::Card],
            Self::Save => vec![Task::Save, Task::Card],
            Self::Both => vec![Task::Copy, Task::Save, Task::Card],
            Self::Ask => vec![],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format { #[default] Png, Jpg }

/// What a click does: on the icon by the clock, or on the card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum IconClick { #[default] Popup, Area, Shots }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardClick { #[default] Draw, Open, Folder, Copy, Nothing }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Corner { #[default] Right, Left, TopRight, TopLeft }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Code { #[default] Hex, Rgb, Hsl }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub anchor: Option<(i32, i32)>,

    // After a shot
    pub tasks: Vec<Task>,

    // Taking one
    pub pointer: bool,
    /// Seconds before it's taken.
    pub delay: u32,
    /// Letting go of the button takes it. Otherwise the area can still be moved until Enter.
    pub quick: bool,
    /// How much darker the rest of the screen gets, in percent.
    pub dim: u32,
    pub lens: bool,
    pub lens_square: bool,
    /// How many dots of the screen it shows across.
    pub lens_dots: u32,
    pub cross: bool,
    pub info: bool,
    /// Pointing at a window picks all of it.
    pub windows: bool,
    pub bar: bool,
    pub tips: bool,
    pub one_screen: bool,
    /// A fixed size for every area, if there is one.
    pub fixed: Option<(u32, u32)>,
    pub hide_secrets: bool,
    pub last: Option<Box2>,
    /// For how many more shots there's a line of help. Always and never have their own numbers.
    pub help: u8,

    // Drawing
    pub styles: HashMap<Tool, Style>,
    pub tool: Tool,
    pub letter_steps: bool,

    // Files
    pub folder: Option<PathBuf>,
    pub sub: Sub,
    pub naming: Naming,
    pub format: Format,
    pub quality: u8,
    /// A PNG bigger than this many MB is saved as a JPG. 0 for never.
    pub jpg_over: u32,
    /// In percent.
    pub scale: u32,
    pub number: u32,

    // The card
    /// Seconds it stays. 0 until it's closed.
    pub card_stays: u32,
    pub corner: Corner,
    pub card_click: CardClick,
    pub card_big: bool,
    pub card_in_games: bool,

    // Pins
    pub pin_edge: bool,
    pub pin_shadow: bool,
    /// Percent.
    pub pin_solid: u32,
    pub pin_step: u32,

    // Text and colours
    pub join: bool,
    pub find_words: bool,
    pub code: Code,

    // Keys
    pub keys: Vec<(Job, Option<Combo>)>,
    /// Snap gets its keys even if another program, such as ShareX, asked for them first.
    pub before_others: bool,

    // General
    pub icon_click: IconClick,
    pub to_clips: bool,
    /// How loud its sounds are, in percent. 0 for none.
    pub sounds: u8,
    /// How loud they were when they were last on.
    pub loud: u8,
    /// The shutter has a switch of its own.
    pub shot_sound: bool,
    pub still: bool,
    pub advanced: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        let page_up = Combo::just(PAGE_UP);
        Self {
            anchor: None,
            tasks: Way::Both.tasks(),
            // What's usual for taking a shot.
            pointer: true, delay: 0, quick: true, dim: 20, lens: true, lens_square: false, lens_dots: 15, cross: false, info: true, windows: true, bar: true, tips: true, one_screen: false,
            fixed: None, hide_secrets: true, last: None, help: HELP_FIRST,
            styles: HashMap::new(), tool: Tool::Square, letter_steps: false,
            folder: None, sub: Sub::Month, naming: Naming::Date, format: Format::Png, quality: 90, jpg_over: 2, scale: 100, number: 1,
            card_stays: 3, corner: Corner::Right, card_click: CardClick::Draw, card_big: false, card_in_games: false,
            pin_edge: true, pin_shadow: true, pin_solid: 100, pin_step: 10,
            join: false, find_words: true, code: Code::Hex,
            // The one with the picture on it, and Page Up with others.
            keys: vec![
                (Job::Area, Some(Combo::just(PRINT))),
                (Job::Area, Some(page_up)),
                (Job::Screen, Some(Combo { alt: true, ..page_up })),
                (Job::Window, Some(Combo { ctrl: true, ..page_up })),
                (Job::Everything, None),
                (Job::Again, None),
                (Job::Words, None),
                (Job::Colour, None),
                (Job::Unpin, None),
            ],
            before_others: true,
            icon_click: IconClick::Popup, to_clips: true, sounds: 0, loud: 50, shot_sound: true, still: false, advanced: false,
        }
    }
}

impl Prefs {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        // A map with something else than words as its keys has to become a list first.
        disk::write(path, &serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?)
    }

    pub fn does(&self, task: Task) -> bool {
        self.tasks.contains(&task)
    }

    /// Two ways of saving at once would only be in each other's way.
    pub fn flip(&mut self, task: Task) {
        if self.does(task) {
            self.tasks.retain(|other| *other != task);
            return;
        }
        self.tasks.push(task);
        match task {
            Task::Save => self.tasks.retain(|other| *other != Task::SaveAs),
            Task::SaveAs => self.tasks.retain(|other| *other != Task::Save),
            // One clipboard.
            Task::Copy => self.tasks.retain(|other| !matches!(other, Task::Words | Task::Path)),
            Task::Words => self.tasks.retain(|other| !matches!(other, Task::Copy | Task::Path)),
            Task::Path => {
                self.tasks.retain(|other| !matches!(other, Task::Copy | Task::Words));
                if !self.does(Task::SaveAs) && !self.does(Task::Save) {
                    self.tasks.push(Task::Save);
                }
            }
            Task::Show if !self.does(Task::SaveAs) && !self.does(Task::Save) => self.tasks.push(Task::Save),
            _ => {}
        }
    }

    /// Where it goes, whatever else happens. None if it's only pinned or read, for example.
    pub fn way(&self) -> Option<Way> {
        match (self.does(Task::Copy), self.does(Task::Save) || self.does(Task::SaveAs)) {
            (true, true) => Some(Way::Both),
            (true, false) => Some(Way::Copy),
            (false, true) => Some(Way::Save),
            (false, false) => self.asks().then_some(Way::Ask),
        }
    }

    /// Changes where it goes, and leaves the rest as it is where the two go together.
    pub fn go(&mut self, way: Way) {
        if way == Way::Ask {
            // Nothing may happen by itself, or there would be nothing to ask.
            return self.tasks.retain(|task| *task == Task::Draw);
        }
        let asked = self.asks();
        let (copy, save) = (way != Way::Save, way != Way::Copy);
        self.tasks.retain(|task| match task {
            Task::Copy => false,
            Task::Words => !copy,
            Task::Path => !copy && save,
            Task::Save | Task::SaveAs | Task::Show => save,
            _ => true,
        });
        if copy {
            self.tasks.push(Task::Copy);
        }
        if save && !self.does(Task::SaveAs) && !self.does(Task::Save) {
            self.tasks.push(Task::Save);
        }
        if asked && !self.does(Task::Card) {
            self.tasks.push(Task::Card);
        }
    }

    /// Whether the card asks what to do, as nothing happens by itself.
    pub fn asks(&self) -> bool {
        !self.tasks.iter().any(|task| !matches!(task, Task::Card | Task::Draw))
    }

    pub fn style(&self, tool: Tool) -> Style {
        self.styles.get(&tool).copied().unwrap_or_else(|| Style::of(tool))
    }

    /// The keys that do this, no more than two.
    pub fn keys_of(&self, job: Job) -> Vec<Combo> {
        self.keys.iter().filter(|(other, _)| *other == job).filter_map(|(_, key)| *key).take(2).collect()
    }

    /// Changes its first or second key, or takes that one away. A key can only do one thing, so whoever had it loses it.
    pub fn set_key(&mut self, job: Job, which: usize, key: Option<Combo>) {
        self.keys.retain(|(other, had)| *other == job || key.is_none() || *had != key);
        let mut now = self.keys_of(job);
        if which < now.len() {
            now.remove(which);
        }
        now.retain(|had| Some(*had) != key);
        if let Some(key) = key {
            now.insert(which.min(now.len()), key);
        }
        self.keys.retain(|(other, _)| *other != job);
        self.keys.extend(now.into_iter().map(|key| (job, Some(key))));
    }

    /// The way it came. Where the icon is and how far the numbers got aren't settings.
    pub fn reset(&mut self) {
        *self = Self { anchor: self.anchor, number: self.number, last: self.last, ..Self::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_comes_back_and_nonsense_gives_the_usual() {
        let folder = std::env::temp_dir().join(format!("snap-prefs-{}", std::process::id()));
        let file = folder.join("settings.json");
        assert_eq!(Prefs::load(&file), Prefs::default());
        let mut prefs = Prefs { dim: 50, fixed: Some((640, 480)), last: Some(Box2::new(1, 2, 3, 4)), ..Default::default() };
        prefs.styles.insert(Tool::Arrow, Style { size: 9.0, ..Style::of(Tool::Arrow) });
        prefs.save(&file).unwrap();
        assert_eq!(Prefs::load(&file), prefs);
        std::fs::write(&file, "{\"dim\": 10, \"something new\": 3}").unwrap();
        assert_eq!(Prefs::load(&file), Prefs { dim: 10, ..Default::default() });
        std::fs::write(&file, "{\"dim\": ").unwrap();
        assert_eq!(Prefs::load(&file), Prefs::default());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_ready_made_ways_are_recognised() {
        let mut prefs = Prefs::default();
        for way in [Way::Copy, Way::Save, Way::Both, Way::Ask] {
            prefs.tasks = way.tasks();
            assert_eq!(prefs.way(), Some(way));
            assert_eq!(prefs.asks(), way == Way::Ask);
        }
        prefs.flip(Task::Pin);
        assert_eq!(prefs.way(), None);
    }

    #[test]
    fn where_it_goes_changes_without_losing_the_rest() {
        let mut prefs = Prefs::default();
        prefs.flip(Task::Pin);
        prefs.flip(Task::Draw);
        prefs.go(Way::Copy);
        assert_eq!(prefs.way(), Some(Way::Copy));
        assert!(prefs.does(Task::Pin) && prefs.does(Task::Draw) && prefs.does(Task::Card) && !prefs.does(Task::Save));
        prefs.go(Way::Save);
        prefs.flip(Task::Path);
        assert_eq!(prefs.way(), Some(Way::Save));
        prefs.go(Way::Both);
        assert!(!prefs.does(Task::Path) && prefs.does(Task::Save));
        // Asking means that nothing happens by itself, and the card is there again after it.
        prefs.go(Way::Ask);
        assert!(prefs.asks() && prefs.does(Task::Draw) && !prefs.does(Task::Pin));
        prefs.go(Way::Copy);
        assert!(prefs.does(Task::Card) && prefs.does(Task::Copy));
    }

    #[test]
    fn only_one_thing_goes_on_the_clipboard_and_a_path_needs_a_file() {
        let mut prefs = Prefs { tasks: Way::Copy.tasks(), ..Default::default() };
        prefs.flip(Task::Path);
        assert!(prefs.does(Task::Path) && prefs.does(Task::Save) && !prefs.does(Task::Copy));
        prefs.flip(Task::Words);
        assert!(prefs.does(Task::Words) && !prefs.does(Task::Path));
        prefs.flip(Task::SaveAs);
        assert!(!prefs.does(Task::Save));
    }

    #[test]
    fn a_key_does_one_thing() {
        let mut prefs = Prefs::default();
        let (print, up, other) = (Combo::just(PRINT), Combo::just(PAGE_UP), Combo { alt: true, ..Combo::just(0x41) });
        assert_eq!(prefs.keys_of(Job::Area), [print, up]);
        prefs.set_key(Job::Words, 0, Some(up));
        assert_eq!((prefs.keys_of(Job::Words), prefs.keys_of(Job::Area)), (vec![up], vec![print]));
        // Two for the same thing, each of which can be changed or taken away.
        prefs.set_key(Job::Words, 1, Some(other));
        prefs.set_key(Job::Words, 0, Some(print));
        assert_eq!((prefs.keys_of(Job::Words), prefs.keys_of(Job::Area)), (vec![print, other], vec![]));
        prefs.set_key(Job::Words, 1, None);
        assert_eq!(prefs.keys_of(Job::Words), [print]);
    }
}
