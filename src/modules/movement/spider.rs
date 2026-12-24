//! `systems.modules.movement.Spider`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::me;
use crate::settings::{Setting, Settings, double};
use mod_api::ClientHost;

#[derive(Clone)]
struct Set {
    speed: Setting<f64>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let speed = sg_general.add(double("climb-speed", "The speed you go up blocks.", 0.2).min(0.0));
        Set { speed }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "spider", "Allows you to climb walls like a spider."), Spider::new);
}

// ---- behaviour
struct Spider {
    s: Set,
}

impl Spider {
    fn new(settings: &Settings) -> Self {
        Spider { s: Set::new(settings) }
    }
}

impl Behaviour for Spider {
    fn tick_post(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let Some(me) = me() else { return };
        let p = me.body();
        if !p.h_collision || p.velocity[1] >= 0.2 {
            return;
        }
        me.set_velocity(p.velocity[0], self.s.speed.get(), p.velocity[2]);
    }
}
