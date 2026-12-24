//! `systems.modules.movement.HighJump`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, double};

#[derive(Clone)]
struct Set {
    multiplier: Setting<f64>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let multiplier = sg_general.add(double("jump-multiplier", "Jump height multiplier.", 1.0).min(0));
        Set { multiplier }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "high-jump", "Makes you jump higher than normal."), HighJump::new);
}

// ---- behaviour
struct HighJump {
    s: Set,
}

impl HighJump {
    fn new(settings: &Settings) -> Self {
        HighJump { s: Set::new(settings) }
    }
}

impl Behaviour for HighJump {
    fn jump_velocity(&mut self, _: &Module, multiplier: &mut f32) {
        *multiplier = (f64::from(*multiplier) * self.s.multiplier.get()) as f32;
    }
}
