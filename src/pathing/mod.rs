//! `pathing.PathManagers.get()`: `BaritonePathManager` where Baritone is installed, else `NopPathManager`, whose calls do
//! nothing. The pause process and the direction goal's tick live in `baritone::api`.
#[cfg(feature = "baritone")]
mod descriptions;
#[cfg(feature = "baritone")]
mod manager;
#[cfg(feature = "baritone")]
pub mod settings;
#[cfg(not(feature = "baritone"))]
#[path = "nop.rs"]
mod manager;
#[cfg(not(feature = "baritone"))]
#[path = "nop_settings.rs"]
pub mod settings;

pub use manager::*;

/// `ISettings`' four wrappers.
#[derive(Clone, Copy)]
pub enum Assume {
    WalkOnWater,
    WalkOnLava,
    Step,
    NoFall,
}
