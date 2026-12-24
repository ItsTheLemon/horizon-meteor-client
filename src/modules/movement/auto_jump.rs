//! `systems.modules.movement.AutoJump`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::me;
use crate::settings::{Setting, Settings, double};
use mod_api::ClientHost;

crate::meteor_enum!(
    pub enum JumpWhen { Sprinting => "Sprinting", Walking => "Walking", Always => "Always" }
);
crate::meteor_enum!(
    pub enum Mode { Jump => "Jump", LowHop => "LowHop" }
);

#[derive(Clone)]
struct Set {
    mode: Setting<Mode>,
    jump_if: Setting<JumpWhen>,
    velocity_height: Setting<f64>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let mode = sg_general.add(Mode::setting("mode", "The method of jumping.", Mode::Jump));
        let jump_if = sg_general.add(JumpWhen::setting("jump-if", "Jump if.", JumpWhen::Always));
        let velocity_height = sg_general.add(double("velocity-height", "The distance that velocity mode moves you.", 0.25).min(0).slider_max(2));
        Set { mode, jump_if, velocity_height }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "auto-jump", "Automatically jumps."), AutoJump::new);
}

// ---- behaviour
struct AutoJump {
    s: Set,
}

impl AutoJump {
    fn new(settings: &Settings) -> Self {
        AutoJump { s: Set::new(settings) }
    }
}

impl Behaviour for AutoJump {
    fn tick_pre(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let Some(me) = me() else { return };
        let p = me.body();
        let jump = match self.s.jump_if.get() {
            JumpWhen::Sprinting => p.sprinting && p.is_moving(),
            JumpWhen::Walking => p.is_moving(),
            JumpWhen::Always => true,
        };
        if !p.on_ground || p.shift || !jump {
            return;
        }
        if self.s.mode.get() == Mode::Jump {
            me.jump();
        } else {
            me.set_velocity_y(self.s.velocity_height.get());
        }
    }
}
