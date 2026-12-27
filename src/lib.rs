//! Everything about shots that can be tested without a window. What touches the PC goes through `machine::Machine`.

pub mod bake;
pub mod disk;
pub mod effects;
pub mod icons;
pub mod keys;
pub mod machine;
pub mod marks;
pub mod names;
pub mod prefs;
pub mod shots;
#[cfg(windows)]
pub mod win;

pub const NAME: &str = "Snap";
