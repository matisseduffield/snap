//! The shots that were saved: a list of files, never the pictures themselves.

use crate::disk;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::{Path, PathBuf}};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shot {
    pub file: PathBuf,
    /// Seconds since 1970.
    pub at: u64,
    pub wide: u32,
    pub high: u32,
    pub app: String,
    /// What's written on it, if that was looked for.
    pub words: String,
    /// For a recording: how many seconds it is, at least one, and a small picture of it.
    pub long: u32,
    pub still: Option<PathBuf>,
    /// Its link, how it's taken offline (see `share::Accounts::undo`), and when both end by themselves, or nought.
    pub link: String,
    pub undo: String,
    pub ends: u64,
}

impl Shot {
    pub fn is_film(&self) -> bool {
        self.long > 0
    }

    /// Whether something of it can still be online.
    pub fn is_online(&self, now: u64) -> bool {
        !(self.undo.is_empty() && self.link.is_empty()) && (self.ends == 0 || now < self.ends)
    }

    /// Whether it can be taken away from there.
    pub fn can_undo(&self, now: u64) -> bool {
        !self.undo.is_empty() && self.is_online(now)
    }

    /// Its link, if that still leads somewhere.
    pub fn good_link(&self, now: u64) -> Option<&str> {
        // Not one that ends while it's being sent to somebody.
        (!self.link.is_empty() && (self.ends == 0 || now + 3600 < self.ends)).then_some(&self.link)
    }

    pub fn name(&self) -> String {
        self.file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
    }

    pub fn has(&self, wanted: &str) -> bool {
        let all = format!("{} {} {}", self.name(), self.app, self.words).to_lowercase();
        wanted.to_lowercase().split_whitespace().all(|part| all.contains(part))
    }
}

/// More than this and the oldest are forgotten. Their files stay.
const MOST: usize = 5000;

#[derive(Default)]
pub struct Shots {
    file: PathBuf,
    /// The newest first.
    pub all: Vec<Shot>,
}

impl Shots {
    pub fn load(file: PathBuf) -> Self {
        // One that makes no sense doesn't take the others with it.
        let all = disk::read(&file).and_then(|bytes| serde_json::from_slice::<Vec<serde_json::Value>>(&bytes).map_err(|_| disk::set_aside(&file)).ok()).unwrap_or_default();
        Self { file, all: all.into_iter().filter_map(|shot| serde_json::from_value(shot).ok()).collect() }
    }

    pub fn keep(&self) -> Result<(), String> {
        disk::write(&self.file, &serde_json::to_vec(&self.all).map_err(|e| e.to_string())?)
    }

    pub fn add(&mut self, shot: Shot) -> Result<(), String> {
        self.all.retain(|other| other.file != shot.file);
        self.all.insert(0, shot);
        self.all.truncate(MOST);
        self.keep()
    }

    /// Their files are gone, so they're forgotten.
    pub fn forget(&mut self, gone: &[PathBuf]) {
        self.all.retain(|shot| !gone.contains(&shot.file));
    }
}

/// Which of these files are gone. Those on a drive that isn't there right now aren't: they come back with it.
pub fn gone(files: Vec<PathBuf>, is_there: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    let mut drives = HashMap::new();
    let mut has_drive = |file: &Path| file.ancestors().last().is_none_or(|drive| *drives.entry(drive.to_owned()).or_insert_with(|| is_there(drive)));
    files.into_iter().filter(|file| has_drive(file) && !is_there(file)).collect()
}

/// How long ago that was, in a few letters.
pub fn ago(at: u64, now: u64) -> String {
    match now.saturating_sub(at) {
        0..60 => "now".into(),
        gone @ 60..3600 => format!("{}m", gone / 60),
        gone @ 3600..86_400 => format!("{}h", gone / 3600),
        gone => format!("{}d", gone / 86_400),
    }
}

/// Minutes and seconds, and hours if there are any.
pub fn time(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

/// How big a file is.
pub fn weight(bytes: u64) -> String {
    match bytes as f64 / f64::from(1 << 20) {
        less if less < 0.1 => format!("{} KB", bytes.div_ceil(1024)),
        less if less < 10.0 => format!("{less:.1} MB"),
        less if less < 1000.0 => format!("{less:.0} MB"),
        more => format!("{:.1} GB", more / 1024.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_is_first_and_what_is_gone_is_forgotten() {
        let folder = std::env::temp_dir().join(format!("snap-shots-{}", std::process::id()));
        let mut shots = Shots::load(folder.join("shots.json"));
        for name in ["a", "b", "a"] {
            shots.add(Shot { file: name.into(), app: "Paint".into(), words: "Left lever first".into(), ..Default::default() }).unwrap();
        }
        let mut again = Shots::load(folder.join("shots.json"));
        assert_eq!(again.all.iter().map(Shot::name).collect::<Vec<_>>(), ["a", "b"]);
        assert!(again.all[0].has("LEVER paint") && !again.all[0].has("lever right"));
        again.forget(&gone(vec!["a".into(), "b".into()], |file| file != Path::new("a")));
        assert_eq!(again.all.iter().map(Shot::name).collect::<Vec<_>>(), ["b"]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn shots_on_a_drive_that_is_not_there_are_kept() {
        let files = vec![PathBuf::from("/there/a"), PathBuf::from("/there/b"), PathBuf::from("elsewhere/c")];
        let left = |drive: &'static str| gone(files.clone(), move |path| path == Path::new(drive) || path == Path::new("/there/b"));
        // The drive of the last one is the folder the program runs in.
        assert_eq!(left("/"), [PathBuf::from("/there/a")]);
        assert_eq!(left(""), [PathBuf::from("elsewhere/c")]);
    }

    #[test]
    fn a_broken_line_does_not_take_the_list_with_it() {
        let folder = std::env::temp_dir().join(format!("snap-shots-broken-{}", std::process::id()));
        disk::write(&folder.join("shots.json"), br#"[{"file": "a", "at": 3}, {"file": "b", "at": "noon"}, {"file": "c", "new": 1}]"#).unwrap();
        assert_eq!(Shots::load(folder.join("shots.json")).all.iter().map(Shot::name).collect::<Vec<_>>(), ["a", "c"]);
        disk::write(&folder.join("shots.json"), b"[{").unwrap();
        assert!(Shots::load(folder.join("shots.json")).all.is_empty() && folder.join("shots.broken").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_recording_says_how_long_and_how_big_it_is() {
        assert_eq!([7, 75, 3725].map(time), ["0:07", "1:15", "1:02:05"]);
        assert_eq!([900, 4_404_019, 52_428_800, 3 << 30].map(weight), ["1 KB", "4.2 MB", "50 MB", "3.0 GB"]);
    }

    #[test]
    fn time_is_told_briefly() {
        assert_eq!([0, 59, 60, 7200, 200_000].map(|gone| ago(1_000_000, 1_000_000 + gone)), ["now", "now", "1m", "2h", "2d"]);
    }
}
