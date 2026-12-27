//! The shots that were saved: a list of files, never the pictures themselves.

use crate::disk;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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
}

impl Shot {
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
        let all = std::fs::read(&file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        Self { file, all }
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

    /// Those whose files are gone are forgotten. True if there were any.
    pub fn check(&mut self, is_there: impl Fn(&Path) -> bool) -> bool {
        let before = self.all.len();
        self.all.retain(|shot| is_there(&shot.file));
        before != self.all.len()
    }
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
        assert!(again.check(|file| file != Path::new("a")) && !again.check(|_| true));
        assert_eq!(again.all.len(), 1);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn time_is_told_briefly() {
        assert_eq!([0, 59, 60, 7200, 200_000].map(|gone| ago(1_000_000, 1_000_000 + gone)), ["now", "now", "1m", "2h", "2d"]);
    }
}
