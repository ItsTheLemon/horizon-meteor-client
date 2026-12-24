//! `systems.modules.movement.Sneak`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings};
use mod_api::ClientHost;

crate::meteor_enum!(
    pub enum Mode { Packet => "Packet", Vanilla => "Vanilla" }
);

#[derive(Clone)]
struct Set {
    mode: Setting<Mode>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let mode = sg_general.add(Mode::setting("mode", "Which method to sneak.", Mode::Vanilla));
        Set { mode }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "sneak", "Sneaks for you"), Sneak::new);
}

super::shared!("sneak");

// ---- behaviour
struct Sneak;

impl Sneak {
    fn new(settings: &Settings) -> Self {
        share(&Set::new(settings));
        Sneak
    }
}

fn does(mode: Mode) -> bool {
    on().is_some_and(|s| s.mode.get() == mode) && crate::motion::body().is_some_and(|p| !p.flying)
}

/// `doPacket()`: only the server hears of it.
pub fn packet() -> bool {
    does(Mode::Packet)
}

impl Behaviour for Sneak {
    /// KeyboardInputMixin, `doVanilla()`.
    fn movement_input(&mut self, _: &Module, _: &dyn ClientHost, event: &mut mod_api::MovementInputEvent) {
        if does(Mode::Vanilla) {
            event.sneak = true;
        }
    }
}
