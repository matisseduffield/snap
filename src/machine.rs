//! The PC as Snap sees it. `win.rs` is the real one; here is one that isn't there, for tests and pictures.

use crate::{
    keys::{Combo, Heard, Job},
    marks::Box2,
    names::When,
};
use image::RgbaImage;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

/// A window that could be shot. The one in front comes first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pane {
    pub area: Box2,
    pub title: String,
    pub app: String,
    /// A part of the window before it, such as its page without the frame around it.
    pub part: bool,
}

/// Everything there was to see at one moment. All places are counted from the top left of the picture.
#[derive(Clone, Default)]
pub struct Grab {
    pub picture: RgbaImage,
    /// Where the picture starts on the desktop.
    pub origin: (i32, i32),
    pub screens: Vec<Box2>,
    pub panes: Vec<Pane>,
    /// Where the window that has the keyboard is.
    pub front: Option<Box2>,
    pub pointer: (i32, i32),
    /// Something fills a whole screen, most likely a game.
    pub game: bool,
}

impl Grab {
    pub fn whole(&self) -> Box2 {
        Box2::new(0, 0, self.picture.width() as i32, self.picture.height() as i32)
    }

    /// The screen with this dot on it.
    pub fn screen(&self, x: i32, y: i32) -> Box2 {
        self.screens.iter().find(|screen| screen.holds(x, y)).or(self.screens.first()).copied().unwrap_or(self.whole())
    }

    /// The smallest thing in the window that's pointed at.
    pub fn pane(&self, x: i32, y: i32) -> Option<&Pane> {
        let front = self.panes.iter().position(|pane| !pane.part && pane.area.holds(x, y))?;
        let parts = self.panes[front + 1..].iter().take_while(|pane| pane.part);
        parts.filter(|pane| pane.area.holds(x, y)).min_by_key(|pane| i64::from(pane.area.wide()) * i64::from(pane.area.high())).or(Some(&self.panes[front]))
    }

    pub fn app_at(&self, area: Box2) -> String {
        let middle = ((area.left + area.right) / 2, (area.top + area.bottom) / 2);
        self.panes.iter().find(|pane| !pane.part && pane.area.holds(middle.0, middle.1)).map(|pane| pane.app.clone()).unwrap_or_default()
    }
}

/// What must never be on a shot, however it got on the screen.
pub const SECRET: [&str; 2] = ["stash", "swap"];

/// The parts of the picture where such a window can be seen: what's in front of it stays.
pub fn secret_parts(panes: &[Pane]) -> Vec<Box2> {
    let mut found = Vec::new();
    for (at, pane) in panes.iter().enumerate().filter(|(_, pane)| !pane.part && SECRET.contains(&pane.app.to_lowercase().as_str())) {
        let mut left = vec![pane.area];
        for before in panes[..at].iter().filter(|before| !before.part) {
            left = left.into_iter().flat_map(|piece| piece.without(before.area)).collect();
        }
        found.extend(left);
    }
    found
}

/// How a pin looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PinLook {
    pub edge: bool,
    pub shadow: bool,
    pub solid: u32,
    pub step: u32,
    /// It's there at once, and gone at once.
    pub still: bool,
    /// What's copied from it stays out of Clips.
    pub quiet: bool,
}

pub trait Machine: Send + Sync {
    /// Whether nothing of it is real.
    fn pretends(&self) -> bool {
        false
    }
    fn grab(&self, pointer: bool, hide_secrets: bool) -> Result<Grab, String>;
    /// `quiet` keeps it out of what watches the clipboard, such as Clips.
    fn copy_picture(&self, picture: &RgbaImage, quiet: bool) -> Result<(), String>;
    fn copy_words(&self, words: &str, quiet: bool) -> Result<(), String>;
    /// One line for each line on the picture.
    fn read(&self, picture: &RgbaImage) -> Result<Vec<String>, String>;
    /// `at` is where its corner was on the desktop.
    fn pin(&self, picture: RgbaImage, at: (i32, i32), look: PinLook);
    fn unpin_all(&self);
    /// Its folder, with the file picked out.
    fn show(&self, file: &Path);
    fn open(&self, file: &Path);
    fn ask_file(&self, usual: &Path) -> Option<PathBuf>;
    fn ask_folder(&self, now: &Path) -> Option<PathBuf>;
    /// To the Recycle Bin.
    fn bin(&self, file: &Path) -> Result<(), String>;
    fn pictures(&self) -> PathBuf;
    fn when(&self) -> When;
    fn local(&self, unix: u64) -> When;
    /// Listens for these from now on instead of what was asked before.
    fn hear(&self, keys: Vec<(Job, Combo)>, before_others: bool, tell: Arc<dyn Fn(Job) + Send + Sync>) -> Vec<(Job, Heard)>;
    /// Waits for the next key that's pressed. None for Escape, or if nobody presses anything.
    fn next_key(&self) -> Option<Combo>;
    fn move_pointer(&self, x: i32, y: i32);
}

#[cfg(windows)]
pub fn find() -> Arc<dyn Machine> {
    if std::env::var_os("SNAP_MADE_UP").is_some() { Arc::new(MadeUp::default()) } else { Arc::new(crate::win::Pc::default()) }
}

#[cfg(not(windows))]
pub fn find() -> Arc<dyn Machine> {
    Arc::new(MadeUp::default())
}

/// `SNAP_MADE_UP=1` gives the app its own name for this, so it's never mistaken for the real one.
pub fn known_as() -> &'static str {
    if cfg!(windows) && std::env::var_os("SNAP_MADE_UP").is_some() { "SnapMadeUp" } else { crate::NAME }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Did { Copied(u32, u32), Words(String), Hushed, Pinned(u32, u32, (i32, i32)), Unpinned, Showed(PathBuf), Opened(PathBuf), Binned(PathBuf), Heard(usize), Moved(i32, i32) }

/// A PC that isn't there. What's done to it is only written down.
pub struct MadeUp {
    pub grab: Grab,
    pub did: Mutex<Vec<Did>>,
    pub folder: PathBuf,
    pub taken: Vec<Job>,
    pub next: Mutex<Option<Combo>>,
}

impl Default for MadeUp {
    fn default() -> Self {
        let picture = RgbaImage::from_fn(1280, 720, |x, y| {
            let page = (160..1120).contains(&x) && (90..610).contains(&y);
            image::Rgba(if page { [250, 250, 252, 255] } else { [(70 + y / 12) as u8, (110 + x / 20) as u8, 150, 255] })
        });
        let pane = |area, title: &str, app: &str, part| Pane { area, title: title.into(), app: app.into(), part };
        let grab = Grab {
            picture,
            screens: vec![Box2::new(0, 0, 1280, 720)],
            panes: vec![
                pane(Box2::new(160, 90, 1120, 610), "Lighthouse Cabin", "Browser", false),
                pane(Box2::new(160, 140, 1120, 610), "", "Browser", true),
                pane(Box2::new(0, 0, 1280, 720), "Notes", "Notes", false),
            ],
            front: Some(Box2::new(160, 90, 1120, 610)),
            pointer: (640, 360),
            ..Default::default()
        };
        static MANY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let many = MANY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Self { grab, did: Mutex::default(), folder: std::env::temp_dir().join(format!("snap-made-up-{}-{many}", std::process::id())), taken: Vec::new(), next: Mutex::default() }
    }
}

impl MadeUp {
    fn did(&self, did: Did) {
        self.did.lock().unwrap().push(did);
    }

    pub fn take(&self) -> Vec<Did> {
        std::mem::take(&mut self.did.lock().unwrap())
    }
}

const NOW: When = When { year: 2026, month: 12, day: 27, hour: 20, minute: 15, second: 30 };

impl Machine for MadeUp {
    fn pretends(&self) -> bool {
        true
    }
    fn grab(&self, _: bool, _: bool) -> Result<Grab, String> {
        Ok(self.grab.clone())
    }
    fn copy_picture(&self, picture: &RgbaImage, _: bool) -> Result<(), String> {
        self.did(Did::Copied(picture.width(), picture.height()));
        Ok(())
    }
    fn copy_words(&self, words: &str, quiet: bool) -> Result<(), String> {
        if quiet {
            self.did(Did::Hushed);
        }
        self.did(Did::Words(words.into()));
        Ok(())
    }
    fn read(&self, _: &RgbaImage) -> Result<Vec<String>, String> {
        Ok(vec!["Left lever first,".into(), "then the door.".into()])
    }
    fn pin(&self, picture: RgbaImage, at: (i32, i32), _: PinLook) {
        self.did(Did::Pinned(picture.width(), picture.height(), at));
    }
    fn unpin_all(&self) {
        self.did(Did::Unpinned);
    }
    fn show(&self, file: &Path) {
        self.did(Did::Showed(file.into()));
    }
    fn open(&self, file: &Path) {
        self.did(Did::Opened(file.into()));
    }
    fn ask_file(&self, usual: &Path) -> Option<PathBuf> {
        Some(usual.with_file_name("asked.png"))
    }
    fn ask_folder(&self, now: &Path) -> Option<PathBuf> {
        Some(now.join("Elsewhere"))
    }
    fn bin(&self, file: &Path) -> Result<(), String> {
        self.did(Did::Binned(file.into()));
        std::fs::remove_file(file).map_err(|e| e.to_string())
    }
    fn pictures(&self) -> PathBuf {
        self.folder.join("Pictures")
    }
    fn when(&self) -> When {
        NOW
    }
    fn local(&self, unix: u64) -> When {
        let day = (unix / 86_400 % 28) as u32 + 1;
        When { day, hour: (unix / 3600 % 24) as u32, minute: (unix / 60 % 60) as u32, ..NOW }
    }
    fn hear(&self, keys: Vec<(Job, Combo)>, _: bool, _: Arc<dyn Fn(Job) + Send + Sync>) -> Vec<(Job, Heard)> {
        self.did(Did::Heard(keys.len()));
        keys.into_iter().map(|(job, _)| (job, if self.taken.contains(&job) { Heard::Taken } else { Heard::Ours })).collect()
    }
    fn next_key(&self) -> Option<Combo> {
        self.next.lock().unwrap().take()
    }
    fn move_pointer(&self, x: i32, y: i32) {
        self.did(Did::Moved(x, y));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(area: Box2, app: &str) -> Pane {
        Pane { area, app: app.into(), ..Default::default() }
    }

    #[test]
    fn a_password_window_is_hidden_wherever_it_can_be_seen() {
        let panes = [pane(Box2::new(0, 0, 50, 50), "Notes"), pane(Box2::new(20, 20, 100, 100), "Stash"), pane(Box2::new(0, 0, 200, 200), "Browser")];
        let parts = secret_parts(&panes);
        let hidden = |x, y| parts.iter().any(|part| part.holds(x, y));
        assert!(hidden(60, 60) && hidden(30, 90) && !hidden(30, 30) && !hidden(150, 150));
        assert!(secret_parts(&panes[2..]).is_empty());
    }

    #[test]
    fn pointing_finds_the_smallest_part_of_the_window_in_front() {
        let grab = MadeUp::default().grab;
        assert_eq!(grab.pane(640, 300).unwrap().area, Box2::new(160, 140, 1120, 610));
        assert_eq!(grab.pane(640, 100).unwrap().area, Box2::new(160, 90, 1120, 610));
        assert_eq!(grab.pane(10, 10).unwrap().app, "Notes");
        assert!(grab.pane(-5, 0).is_none());
    }
}
