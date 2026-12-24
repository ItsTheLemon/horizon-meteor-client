//! `systems.modules.movement.FastClimb`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::modules::world::timer;
use crate::motion::{Me, me};
use crate::settings::{Setting, Settings, boolean, double};
use mod_api::ClientHost;

#[derive(Clone)]
struct Set {
    timer_mode: Setting<bool>,
    speed: Setting<f64>,
    timer: Setting<f64>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let timer_mode = sg_general.add(boolean("timer-mode", "Use timer.", false));
        let speed = sg_general.add(double("climb-speed", "Your climb speed.", 0.2872).min(0.0).visible({ let timer_mode = timer_mode.clone(); move || !timer_mode.get() }));
        let timer = sg_general.add(double("timer", "The timer value for Timer.", 1.436).min(1).slider_min(1).visible({ let timer_mode = timer_mode.clone(); move || timer_mode.get() }));
        Set { timer_mode, speed, timer }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "fast-climb", "Allows you to climb faster."), FastClimb::new);
}

// ---- behaviour
struct FastClimb {
    s: Set,
    has_timer_override: bool,
}

impl FastClimb {
    fn new(settings: &Settings) -> Self {
        FastClimb { s: Set::new(settings), has_timer_override: false }
    }
    fn reset_timer(&mut self) {
        if std::mem::take(&mut self.has_timer_override) {
            timer::set_override(timer::OFF);
        }
    }
}

fn leather_boots(me: Me) -> bool {
    let host = me.host();
    let feet = crate::utils::player_entity(host).and_then(|e| crate::mobs::equipment(host, e, mod_api::EquipmentSlot::Feet));
    crate::inv::is(host, feet.as_ref(), "minecraft:leather_boots")
}

fn climbing(me: Me) -> bool {
    let p = me.body();
    (p.h_collision || p.jumping)
        && (p.climbing || me.block(p.block_pos()) == "minecraft:powder_snow" && (super::jesus::can_walk_on_powder_snow() || leather_boots(me)))
}

impl Behaviour for FastClimb {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.has_timer_override = false;
    }
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.reset_timer();
    }
    fn tick_pre(&mut self, _: &Module, _: &mut dyn ClientHost) {
        if self.s.timer_mode.get() && me().is_some_and(climbing) {
            self.has_timer_override = true;
            timer::set_override(self.s.timer.get());
        } else {
            self.reset_timer();
        }
    }
    fn tick_post(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let Some(me) = me() else { return };
        if !self.s.timer_mode.get() && climbing(me) {
            let v = me.velocity();
            me.set_velocity(v[0], self.s.speed.get(), v[2]);
        }
    }
}
