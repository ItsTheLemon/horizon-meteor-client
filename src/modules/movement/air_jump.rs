//! `systems.modules.movement.AirJump`.
use crate::keys;
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{body, me};
use crate::settings::{Setting, Settings, boolean};
use mod_api::ClientHost;

#[derive(Clone)]
struct Set {
    maintain_level: Setting<bool>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let maintain_level = sg_general.add(boolean("maintain-level", "Maintains your current Y level when holding the jump key.", false));
        Set { maintain_level }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "air-jump", "Lets you jump in the air."), AirJump::new);
}

// ---- behaviour
struct AirJump {
    s: Set,
    level: i32,
}

impl AirJump {
    fn new(settings: &Settings) -> Self {
        AirJump { s: Set::new(settings), level: 0 }
    }
    fn press(&mut self, host: &dyn ClientHost, key: &str) {
        let Some(me) = me() else { return };
        let p = me.body();
        if super::is_on("freecam") || host.current_screen().is_some() || p.on_ground {
            return;
        }
        if keys::matches(host, keys::JUMP, key) {
            self.level = p.block_pos()[1];
            me.jump();
        } else if keys::matches(host, keys::SHIFT, key) {
            self.level -= 1;
        }
    }
}

impl Behaviour for AirJump {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        if let Some(p) = body() {
            self.level = p.block_pos()[1];
        }
    }
    fn key(&mut self, _: &Module, host: &mut dyn ClientHost, event: &mod_api::InputKeyEvent<'_>) {
        if event.action == mod_api::KeyAction::Press {
            self.press(host, event.key);
        }
    }
    fn tick_pre(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let Some(me) = me() else { return };
        let p = me.body();
        if super::is_on("freecam") || p.on_ground {
            return;
        }
        if self.s.maintain_level.get() && p.block_pos()[1] == self.level && keys::is_down(keys::JUMP) {
            me.jump();
        }
    }
}
