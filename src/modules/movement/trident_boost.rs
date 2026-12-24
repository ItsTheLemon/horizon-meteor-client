//! `systems.modules.movement.TridentBoost`.
use super::shared;
use crate::module::{Behaviour, Category, Info};
use crate::settings::{Setting, Settings, boolean, double};

#[derive(Clone)]
struct Set {
    multiplier: Setting<f64>,
    allow_out_of_water: Setting<bool>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let multiplier = sg_general.add(double("boost", "How much your velocity is multiplied by when using riptide.", 2.0).min(0.1).slider_min(1));
        let allow_out_of_water = sg_general.add(boolean("out-of-water", "Whether riptide should work out of water", true));
        Set { multiplier, allow_out_of_water }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "trident-boost", "Boosts you when using riptide with a trident."), TridentBoost::new);
}

// ---- behaviour
shared!("trident-boost");

struct TridentBoost;

impl TridentBoost {
    fn new(settings: &Settings) -> Self {
        share(&Set::new(settings));
        TridentBoost
    }
}

impl Behaviour for TridentBoost {}

/// `getMultiplier()`.
pub fn multiplier() -> f64 {
    on().map_or(1.0, |s| s.multiplier.get())
}

/// `allowOutOfWater()`.
pub fn allow_out_of_water() -> bool {
    on().is_some_and(|s| s.allow_out_of_water.get())
}
