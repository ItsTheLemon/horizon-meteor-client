//! `systems.modules.world.Timer`, with `RenderTickCounterDynamicMixin` as `tick_target_millis`:
//! the client's tick is shortened by the multiplier.
use crate::module::{Behaviour, Category, Info};
use crate::settings::{Setting, Settings, double};
use std::cell::{Cell, RefCell};

pub const OFF: f64 = 1.0;

thread_local! {
    static MULTIPLIER: RefCell<Option<Setting<f64>>> = const { RefCell::new(None) };
    static OVERRIDE: Cell<f64> = const { Cell::new(OFF) };
}

struct Timer;

pub fn register() {
    crate::modules::add(Info::new(Category::World, "timer", "Changes the speed of everything in your game."), Timer::new);
}

impl Timer {
    fn new(settings: &Settings) -> Self {
        let sg = settings.default_group();
        let m = sg.add(double("multiplier", "The timer multiplier amount.", 1.0).min(0.1).slider_min(0.1));
        MULTIPLIER.set(Some(m));
        Timer
    }
}

impl Behaviour for Timer {}

pub fn multiplier() -> f64 {
    let o = OVERRIDE.get();
    if o != OFF {
        return o;
    }
    if !crate::modules::get("timer").is_some_and(|m| m.is_active()) {
        return OFF;
    }
    MULTIPLIER.with_borrow(|m| m.as_ref().map_or(OFF, Setting::get))
}

/// Another module taking the timer over; `OFF` gives it back.
pub fn set_override(value: f64) {
    OVERRIDE.set(value);
}
