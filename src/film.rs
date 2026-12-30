//! Recording: what's asked for, what comes of it, and what a recording can be told while it runs.
//! How frames get off the screen is in `win/film.rs`, and how they get into a file is up to a `Sink`.

use crate::marks::Box2;
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, time::Duration};

pub mod clock;
pub mod dots;
pub mod hide;
pub mod tones;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Reel { #[default] Video, Gif }

impl Reel {
    pub fn ending(self) -> &'static str {
        match self {
            Self::Video => "mp4",
            Self::Gif => "gif",
        }
    }
}

/// What to record, and how.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub reel: Reel,
    /// The part of the desktop. It may be uneven: a video leaves out the last dot then.
    pub area: Box2,
    /// Frames a second.
    pub rate: u32,
    /// Percent of its real size.
    pub scale: u32,
    /// Percent. How much of the detail stays.
    pub quality: u32,
    pub pointer: bool,
    /// A ring around the pointer for each click.
    pub clicks: bool,
    /// What the PC plays.
    pub sound: bool,
    pub mic: bool,
    pub hide_secrets: bool,
    /// Nothing is looked at sooner than this after it was asked for, as the capture screen may still be fading. The file is made ready meanwhile.
    pub wait: Duration,
    /// The finished file. While it's being made it has `.part` behind its name.
    pub to: PathBuf,
}

/// A finished recording.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub file: PathBuf,
    pub wide: u32,
    pub high: u32,
    pub long: Duration,
    pub bytes: u64,
    /// Its first frame, for the card and the list.
    pub first: RgbaImage,
    /// It worked, but not all of it, such as without the microphone.
    pub but: Option<String>,
}

/// One that's running. Dropping it without a word throws the file away.
pub trait Rolling: Send {
    fn pause(&mut self, on: bool);
    /// What goes on it from now on: what the PC plays, and what the microphone hears. Only what was asked for at the start can come back.
    fn hear(&mut self, sound: bool, mic: bool);
    /// How long it is by now, without the pauses.
    fn long(&self) -> Duration;
    /// It stopped by itself, such as when the disk is full. What there is can still be kept with `stop`.
    fn wrong(&self) -> Option<String>;
    /// Finishes the file. It may take a moment, so not on the window's thread.
    fn stop(self: Box<Self>) -> Result<Made, String>;
}

/// What frames and sound go into.
pub trait Sink: Send {
    /// The dots, blue first, row by row from the top, always as many as it was made for.
    /// The fourth byte of each means nothing. `at` only ever grows.
    fn frame(&mut self, dots: &[u8], at: Duration) -> Result<(), String>;
    /// The same for a frame that already is the way a video keeps it, see `dots::nv12`. False if it can't take one like that.
    fn ready(&mut self, _dots: &[u8], _at: Duration) -> Result<bool, String> {
        Ok(false)
    }
    /// The last frame once more. False if it would rather be given the dots again.
    fn again(&mut self, _at: Duration) -> Result<bool, String> {
        Ok(false)
    }
    /// Left and right in turn, 48,000 of each a second.
    fn sound(&mut self, _samples: &[i16], _at: Duration) -> Result<(), String> {
        Ok(())
    }
    /// `long` is where the last frame ends.
    fn finish(self: Box<Self>, long: Duration) -> Result<(), String>;
}
