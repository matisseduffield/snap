//! The real computer where it runs Linux: its screens and windows, the clipboard, keys that work everywhere, and reading what's on a
//! picture. The screen is read through X11. On Wayland only the desktop itself may take pictures, so it's asked for them.

use crate::{
    cut::{About, Gif, Source},
    film::{Reel, Rolling, Sink, Wanted},
    keys::{Combo, Heard, Job},
    machine::{Grab, Machine, Pane, PinLook, is_secret, most_zoom, secret_parts},
    marks::Box2,
    names::When,
    reading::{Line, lines},
    share::web::{Answer, Ask},
};
use eframe::egui::{Rect, pos2, vec2};
use image::RgbaImage;
use popup::around;
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

mod bare;
mod board;
mod edge;
mod film;
mod keys;
mod pins;
mod screen;
mod web;

use screen::{X, is_wayland};

fn png(picture: &RgbaImage) -> Result<Vec<u8>, String> {
    use image::ImageEncoder;
    let mut png = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new_with_quality(&mut png, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::Adaptive);
    encoder.write_image(picture.as_raw(), picture.width(), picture.height(), image::ExtendedColorType::Rgba8).map_err(|e| e.to_string())?;
    Ok(png)
}

fn when(unix: i64) -> When {
    unsafe {
        let mut at: libc::tm = std::mem::zeroed();
        libc::localtime_r(&unix, &mut at);
        When { year: (at.tm_year + 1900) as u32, month: at.tm_mon as u32 + 1, day: at.tm_mday as u32, hour: at.tm_hour as u32, minute: at.tm_min as u32, second: at.tm_sec as u32 }
    }
}

#[derive(Default)]
pub struct Pc { x: Mutex<Option<Arc<X>>> }

impl Pc {
    fn x(&self) -> Result<Arc<X>, String> {
        let mut x = self.x.lock().unwrap_or_else(|broken| broken.into_inner());
        if let Some(x) = &*x {
            return Ok(x.clone());
        }
        let new = Arc::new(X::new()?);
        *x = Some(new.clone());
        Ok(new)
    }
}

impl Machine for Pc {
    fn grab(&self, pointer: bool, hide_secrets: bool) -> Result<Grab, String> {
        screen::grab(&*self.x()?, pointer, hide_secrets)
    }

    fn copy_picture(&self, picture: &RgbaImage, quiet: bool) -> Result<(), String> {
        board::copy_picture(picture, quiet)
    }

    fn copy_words(&self, words: &str, quiet: bool) -> Result<(), String> {
        board::copy_words(words, quiet)
    }

    fn copy_link(&self, link: &str, picture: Option<&RgbaImage>, quiet: bool, since: &[u32]) -> Result<bool, String> {
        board::copy_link(link, picture, quiet, since)
    }

    fn copies(&self) -> u32 {
        board::count()
    }

    fn copy_file(&self, file: &Path, quiet: bool) -> Result<(), String> {
        board::copy_file(file, quiet)
    }

    fn read(&self, picture: &RgbaImage) -> Result<Vec<String>, String> {
        screen::read(picture)
    }

    fn pin(&self, picture: RgbaImage, at: (i32, i32), look: PinLook) {
        pins::add(picture, at, look);
    }

    fn unpin_all(&self) {
        pins::clear();
    }

    fn has_pins(&self) -> bool {
        pins::MANY.load(std::sync::atomic::Ordering::Relaxed) > 0
    }

    fn show(&self, file: &Path) {
        popup::platform::show_in_folder(file);
    }

    fn open(&self, file: &Path) {
        popup::platform::give(file.as_os_str());
    }

    fn browse(&self, url: &str) {
        if url.starts_with("https://") {
            popup::platform::open_page(url);
        }
    }

    fn send(&self, what: &Ask, sent: &dyn Fn(u32)) -> Result<Answer, String> {
        web::send(what, sent)
    }

    fn lock(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        popup::guard::lock(b"snap", bytes).ok_or_else(|| "Your desktop has no keyring to keep the key in".into())
    }

    fn unlock(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        popup::guard::unlock(b"snap", bytes).map(|found| found.to_vec()).ok_or_else(|| "The key can’t be read any more. Paste it again".into())
    }

    fn ask_file(&self, usual: &Path) -> Option<PathBuf> {
        around::save_as("Save the shot", usual)
    }

    fn ask_folder(&self, _: &Path) -> Option<PathBuf> {
        around::pick("Where shots go", true, &[])
    }

    fn pick_file(&self, says: &str, ending: &str) -> Option<PathBuf> {
        around::pick(says, false, &[(says, &[ending])])
    }

    fn bin(&self, file: &Path) -> Result<(), String> {
        if !file.is_absolute() || !file.is_file() {
            return Err("That file isn’t there".into());
        }
        around::throw_away(file).map_err(|e| format!("That couldn’t be moved to the trash: {e}"))
    }

    fn pictures(&self) -> PathBuf {
        around::own_folder("PICTURES").unwrap_or_else(|| around::home().join("Pictures"))
    }

    fn when(&self) -> When {
        when(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as i64)
    }

    fn local(&self, unix: u64) -> When {
        when(unix as i64)
    }

    fn hear(&self, all: Vec<(Job, Combo)>, _: bool, tell: Arc<dyn Fn(Job) + Send + Sync>) -> Vec<(Job, Heard)> {
        keys::stop_asking();
        keys::listen(&all, tell)
    }

    fn next_key(&self) -> Option<Combo> {
        keys::next()
    }

    fn starts_along(&self) -> bool {
        popup::platform::starts_with_windows()
    }

    fn start_along(&self, on: bool) -> Result<(), String> {
        popup::platform::set_starts_with_windows(on)
    }

    fn move_pointer(&self, x: i32, y: i32) {
        if let Ok(line) = self.x() {
            line.move_pointer((x, y));
        }
    }

    fn pointer(&self) -> (i32, i32) {
        self.x().ok().and_then(|x| x.pointer()).map_or((0, 0), |(at, _)| at)
    }

    fn film(&self, wanted: Wanted) -> Result<Box<dyn Rolling>, String> {
        film::start(wanted)
    }

    fn look_into(&self, file: &Path) -> Result<Box<dyn Source>, String> {
        if file.extension().is_some_and(|ending| ending.eq_ignore_ascii_case("gif")) { Ok(Box::new(Gif::open(file)?)) } else { Ok(Box::new(film::back::Back::open(file)?)) }
    }

    fn sink(&self, file: &Path, reel: Reel, about: About, quality: u32) -> Result<Box<dyn Sink>, String> {
        match reel {
            Reel::Video => film::mp4_sink(file, (about.wide, about.high), about.rate, quality, about.sound),
            Reel::Gif => Ok(Box::new(crate::gif::GifSink::new(file, about.wide, about.high, 100)?)),
        }
    }

    fn edge(&self, around: Option<(Box2, [u8; 3])>) {
        edge::set(around);
    }

    fn dots(&self, area: Box2, hide_secrets: bool) -> Result<RgbaImage, String> {
        if is_wayland() { Err("Scrolling shots need an X11 session for now, this is Wayland".into()) } else { screen::part(&*self.x()?, area, hide_secrets) }
    }

    fn wheel(&self, at: (i32, i32), notches: i32) {
        if let Ok(x) = self.x() {
            x.wheel(at, notches);
        }
    }
}
