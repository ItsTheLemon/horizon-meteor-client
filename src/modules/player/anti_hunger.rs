//! `systems.modules.player.AntiHunger`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{self, Me, Out};
use crate::settings::{Setting, Settings, boolean};
use mod_api::ClientHost;

struct AntiHunger {
    sprint: Setting<bool>,
    on_ground: Setting<bool>,
    last_on_ground: bool,
    ignore_packet: bool,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "anti-hunger", "Reduces (does NOT remove) hunger consumption."),
        |settings: &Settings| {
            let g = settings.default_group();
            AntiHunger {
                sprint: g.add(boolean("sprint", "Spoofs sprinting packets.", true)),
                on_ground: g.add(boolean("on-ground", "Spoofs the onGround flag.", true)),
                last_on_ground: false,
                ignore_packet: false,
            }
        },
    );
}

impl Behaviour for AntiHunger {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.last_on_ground = motion::body().is_some_and(|p| p.on_ground);
    }

    fn packet_sending(&mut self, _: &Module, me: Me, packet: &mut Out) -> bool {
        if self.ignore_packet && matches!(packet, Out::Move(_)) {
            self.ignore_packet = false;
            return true;
        }
        let p = me.body();
        if p.passenger || p.in_water || p.under_water {
            return true;
        }
        match packet {
            Out::Command { action, .. } if self.sprint.get() => *action != motion::START_SPRINTING,
            Out::Move(m) => {
                if self.on_ground.get() && p.on_ground && p.fall_distance <= 0.0 && !p.destroying {
                    m.on_ground = false;
                }
                true
            }
            _ => true,
        }
    }

    fn send_movement_pre(&mut self, _: &Module, me: Me) {
        let on_ground = me.body().on_ground;
        if on_ground && !self.last_on_ground && self.on_ground.get() {
            self.ignore_packet = true; // prevents you from not taking fall damage
        }
        self.last_on_ground = on_ground;
    }
}
