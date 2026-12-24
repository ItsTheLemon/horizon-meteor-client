//! `systems.modules.movement.AntiVoid`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::me;
use crate::settings::{Setting, Settings};
use mod_api::ClientHost;

crate::meteor_enum!(
    pub enum Mode { Flight => "Flight", Jump => "Jump" }
);

#[derive(Clone)]
struct Set {
    mode: Setting<Mode>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let mode = sg_general.add(Mode::setting("mode", "The method to prevent you from falling into the void.", Mode::Jump).on_changed(|mode| activate(*mode)));
        Set { mode }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "anti-void", "Attempts to prevent you from falling into the void."), AntiVoid::new);
}

// ---- behaviour
struct AntiVoid {
    s: Set,
    has_run: bool,
}

thread_local! {
    static WAS_FLIGHT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `onActivate`, which a change of the mode runs too.
fn activate(mode: Mode) {
    if mode == Mode::Flight {
        WAS_FLIGHT.set(super::is_on("flight"));
    }
}

fn flight(host: &mut dyn ClientHost, on: bool) {
    if let Some(m) = crate::modules::get("flight") {
        if m.is_active() != on {
            crate::modules::toggle(&m, host);
        }
    }
}

impl AntiVoid {
    fn new(settings: &Settings) -> Self {
        AntiVoid { s: Set::new(settings), has_run: false }
    }
}

impl Behaviour for AntiVoid {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        activate(self.s.mode.get());
    }
    fn on_deactivate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if !WAS_FLIGHT.get() && self.s.mode.get() == Mode::Flight && host.local_player().is_some() {
            flight(host, false);
        }
    }
    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let Some(me) = me() else { return };
        let (y, min_y) = (me.body().pos[1], f64::from(me.min_y()));
        if y > min_y || y < min_y - 15.0 {
            if self.has_run && self.s.mode.get() == Mode::Flight {
                flight(host, false);
                self.has_run = false;
            }
            return;
        }
        match self.s.mode.get() {
            Mode::Flight => {
                flight(host, true);
                self.has_run = true;
            }
            Mode::Jump => me.jump(),
        }
    }
}
