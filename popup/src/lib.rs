//! What the small taskbar apps share. Taken from Stash and cut down to what a popup without secrets needs.

#[cfg(windows)]
pub mod careful;
pub mod ending;
pub mod look;
pub mod motion;
pub mod notice;
pub mod paint;
pub mod sound;
#[cfg(windows)]
mod taskbar;
#[cfg(any(windows, test))]
mod watch;
#[cfg(windows)]
pub mod platform;
#[cfg(not(windows))]
#[path = "elsewhere.rs"]
pub mod platform;
