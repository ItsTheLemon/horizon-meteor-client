//! `systems.modules.movement.Sprint`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{self, Me, Out, me};
use crate::settings::{Setting, Settings, boolean};
use mod_api::ClientHost;
use super::guimove;

crate::meteor_enum!(
    pub enum Mode { Strict => "Strict", Rage => "Rage" }
);

#[derive(Clone)]
struct Set {
    mode: Setting<Mode>,
    keep_sprint: Setting<bool>,
    unsprint_on_hit: Setting<bool>,
    unsprint_in_water: Setting<bool>,
    perma_sprint: Setting<bool>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let mode = sg_general.add(Mode::setting("sprint-mode", "What mode of sprinting.", Mode::Strict));
        let keep_sprint = sg_general.add(boolean("keep-sprint", "Whether to keep sprinting after attacking.", false));
        let unsprint_on_hit = sg_general.add(boolean("unsprint-on-hit", "Whether to stop sprinting before attacking, to ensure you get crits and sweep attacks.", false));
        let unsprint_in_water = sg_general.add(boolean("unsprint-in-water", "Whether to stop sprinting when in water.", true).visible({ let mode = mode.clone(); move || mode.get() == Mode::Rage }));
        let perma_sprint = sg_general.add(boolean("sprint-while-stationary", "Sprint even when not moving.", false).visible({ let mode = mode.clone(); move || mode.get() == Mode::Rage }));
        Set { mode, keep_sprint, unsprint_on_hit, unsprint_in_water, perma_sprint }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "sprint", "Automatically sprints."), Sprint::new);
}

super::shared!("sprint");

// ---- behaviour
struct Sprint {
    s: Set,
}

impl Sprint {
    fn new(settings: &Settings) -> Self {
        let s = Set::new(settings);
        share(&s);
        Sprint { s }
    }
}

/// `rageSprint()`.
pub fn rage() -> bool {
    on().is_some_and(|s| s.mode.get() == Mode::Rage)
}
/// `unsprintInWater()`.
pub fn unsprint_in_water() -> bool {
    on().is_some_and(|s| s.unsprint_in_water.get())
}
/// `stopSprinting()`: whether an attack ends the sprint.
pub fn stop_sprinting() -> bool {
    on().is_none_or(|s| !s.keep_sprint.get())
}

/// `shouldSprint()`.
pub fn should_sprint(me: Me) -> bool {
    let Some(s) = on() else { return false };
    if me.host().current_screen().is_some() && !guimove::sprint() {
        return false;
    }
    let p = me.body();
    let rage = s.mode.get() == Mode::Rage;
    let movement = if rage { p.zza.abs() + p.xxa.abs() } else { p.zza };
    let least = if p.under_water { f64::from(1.0e-5f32) } else { 0.8 };
    if f64::from(movement) <= least && (!rage || !s.perma_sprint.get()) {
        return false;
    }
    let shallow = p.in_water && !p.under_water;
    // Java's `a && b && passenger ? x : y`
    let strict = if !shallow && !p.mobility_restricted && p.passenger {
        me.vehicle().is_some_and(|v| v.can_sprint && v.local)
    } else {
        p.enough_food && (!p.h_collision || p.minor_collision)
    };
    rage || strict
}

impl Behaviour for Sprint {
    fn tick_post(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let Some(me) = me() else { return };
        if self.s.unsprint_in_water.get() && me.body().in_water {
            return;
        }
        me.set(motion::Set::Sprinting(should_sprint(me)));
    }
    fn packet_sending(&mut self, _: &Module, me: Me, packet: &mut Out) -> bool {
        if self.s.unsprint_on_hit.get() && matches!(packet, Out::Attack { .. }) {
            me.command(motion::STOP_SPRINTING);
            me.set(motion::Set::Sprinting(false));
        }
        true
    }
    fn packet_sent(&mut self, _: &Module, me: Me, packet: &Out) {
        if !self.s.unsprint_on_hit.get() || !self.s.keep_sprint.get() || !matches!(packet, Out::Attack { .. }) {
            return;
        }
        if !should_sprint(me) || me.body().sprinting {
            return;
        }
        me.command(motion::START_SPRINTING);
        me.set(motion::Set::Sprinting(true));
    }
}
