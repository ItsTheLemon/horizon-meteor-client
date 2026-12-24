//! `systems.modules.movement.Parkour`.
use crate::keys;
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{me, moved};
use crate::settings::{Setting, Settings, double};
use mod_api::ClientHost;

#[derive(Clone)]
struct Set {
    edge_distance: Setting<f64>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let edge_distance = sg_general.add(double("edge-distance", "How far from the edge should you jump.", 0.001).range(0.001, 0.1));
        Set { edge_distance }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "parkour", "Automatically jumps at the edges of blocks."), Parkour::new);
}

// ---- behaviour
struct Parkour {
    s: Set,
}

impl Parkour {
    fn new(settings: &Settings) -> Self {
        Parkour { s: Set::new(settings) }
    }
}

impl Behaviour for Parkour {
    fn tick_post(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let Some(me) = me() else { return };
        let p = me.body();
        if !p.on_ground || keys::is_down(keys::JUMP) || p.shift || keys::is_down(keys::SHIFT) {
            return;
        }
        let edge = self.s.edge_distance.get();
        let b = moved(p.bounds(), [0.0, -0.5, 0.0]);
        if me.hits_blocks([b[0] + edge, b[1], b[2] + edge, b[3] - edge, b[4], b[5] - edge]) {
            return;
        }
        me.jump();
    }
}
