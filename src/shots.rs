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
    /// There's no file any more, or there never was. It's only here so that its link can still be taken offline.
    pub gone: bool,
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
    /// There's a list, but it couldn't be read yet.
    unread: bool,
}

impl Shots {
    pub fn load(file: PathBuf) -> Self {
        let all = Self::read(&file);
        Self { file, unread: all.is_err(), all: all.unwrap_or_default() }
    }

    fn read(file: &Path) -> std::io::Result<Vec<Shot>> {
        let Some(bytes) = disk::read(file)? else { return Ok(Vec::new()) };
        // One that makes no sense doesn't take the others with it.
        let all = serde_json::from_slice::<Vec<serde_json::Value>>(&bytes).map_err(|_| disk::set_aside(file)).unwrap_or_default();
        Ok(all.into_iter().filter_map(|shot| serde_json::from_value(shot).ok()).collect())
    }

    /// Tries again if the list couldn't be read before. What was added since then stays. Gives back whether all of it is there now.
    pub fn catch_up(&mut self) -> bool {
        if self.unread
            && disk::opens(&self.file)
            && let Ok(old) = Self::read(&self.file)
        {
            self.unread = false;
            for shot in std::mem::replace(&mut self.all, old).into_iter().rev() {
                self.put(shot);
            }
        }
        !self.unread
    }

    pub fn keep(&mut self) -> Result<(), String> {
        if !self.catch_up() {
            return Err("The list of shots can’t be opened right now".into());
        }
        disk::write(&self.file, &serde_json::to_vec(&self.all).map_err(|e| e.to_string())?)
    }

    pub fn add(&mut self, shot: Shot) -> Result<(), String> {
        self.put(shot);
        self.keep()
    }

    fn put(&mut self, shot: Shot) {
        let now = shot.at;
        self.forget(|other| other.file == shot.file, now);
        // One that's still online goes by another name now that the file is another shot's.
        while let Some(at) = self.all.iter().position(|other| other.file == shot.file) {
            self.all[at].file = self.no_file(&shot.name(), now);
        }
        self.all.insert(0, shot);
        if self.all.len() > MOST {
            let old: Vec<PathBuf> = self.all[MOST..].iter().filter(|shot| !shot.gone).map(|shot| shot.file.clone()).collect();
            self.forget(|shot| old.contains(&shot.file), now);
        }
    }

    /// What one without a file goes by in the list.
    pub fn no_file(&self, name: &str, at: u64) -> PathBuf {
        let free = (1..).map(|n| PathBuf::from(format!("{at}-{n}")).join(name)).find(|file| self.all.iter().all(|other| other.file != *file));
        free.expect("there's always another number")
    }

    /// Those that nothing's left of. One that's still online stays without its picture, or nobody could take it away from there any more.
    /// Gives back how many those are.
    pub fn forget(&mut self, which: impl Fn(&Shot) -> bool, now: u64) -> usize {
        let mut stay = 0;
        self.all.retain_mut(|shot| {
            if !which(shot) {
                return true;
            }
            (shot.gone, shot.still) = (true, None);
            shot.words.clear();
            stay += usize::from(shot.can_undo(now));
            shot.can_undo(now)
        });
        stay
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
        let gone = gone(vec!["a".into(), "b".into()], |file| file != Path::new("a"));
        again.forget(|shot| gone.contains(&shot.file), 0);
        assert_eq!(again.all.iter().map(Shot::name).collect::<Vec<_>>(), ["b"]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_is_still_online_stays_until_it_ends() {
        let folder = std::env::temp_dir().join(format!("snap-shots-online-{}", std::process::id()));
        let mut shots = Shots::load(folder.join("shots.json"));
        let online = |file: &str, ends| Shot { file: file.into(), at: 50, link: "https://i.example/a.png".into(), undo: "imgur:a7".into(), ends, ..Default::default() };
        for shot in [online("a", 0), online("b", 100), Shot { file: "c".into(), link: "https://i.example/c.png".into(), ..Default::default() }] {
            shots.add(shot).unwrap();
        }
        // Another shot gets the name of one that's online: both are there.
        shots.add(Shot { file: "a".into(), at: 60, ..Default::default() }).unwrap();
        assert_eq!(shots.all.iter().map(|shot| (shot.name(), shot.gone, shot.can_undo(60))).collect::<Vec<_>>(), [("a".into(), false, false), ("c".into(), false, false), ("b".into(), false, true), ("a".into(), true, true)]);
        assert_ne!(shots.all[0].file, shots.all[3].file);
        assert_eq!(shots.forget(|_| true, 99), 2);
        assert_eq!(shots.forget(|_| true, 100), 1);
        assert_eq!(shots.all.len(), 1);
        // The list can be as long as it wants to be, but nothing that's online falls off its end.
        shots.all.extend((0..MOST).map(|n| Shot { file: n.to_string().into(), ..Default::default() }));
        shots.all.push(online("last", 0));
        shots.add(Shot { file: "new".into(), at: 60, ..Default::default() }).unwrap();
        assert_eq!((shots.all.len(), shots.all.last().unwrap().name()), (MOST + 1, "last".into()));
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
