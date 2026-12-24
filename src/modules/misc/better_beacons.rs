//! `systems.modules.misc.BetterBeacons`; the screen is in `mixin/misc/beacon_*.rs`.
use crate::module::{Behaviour, Category, Info};

struct BetterBeacons;

pub fn register() {
    crate::modules::add(
        Info::new(Category::Misc, "better-beacons", "Select effects unaffected by beacon level."),
        |_| BetterBeacons,
    );
}

impl Behaviour for BetterBeacons {}

pub fn is_active() -> bool {
    crate::modules::get("better-beacons").is_some_and(|m| m.is_active())
}
