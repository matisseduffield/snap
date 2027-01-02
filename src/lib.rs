//! Everything about shots that can be tested without a window. What touches the PC goes through `machine::Machine`.

pub mod bake;
pub mod crop;
pub mod cut;
pub mod disk;
pub mod effects;
pub mod film;
pub mod gif;
pub mod icons;
pub mod keys;
pub mod machine;
pub mod marks;
pub mod names;
pub mod prefs;
pub mod reading;
pub mod scroll;
pub mod share;
pub mod shots;
pub mod small;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(windows)]
pub mod win;

pub const NAME: &str = "Snap";
