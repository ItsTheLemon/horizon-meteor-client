//! `systems.modules.render.TimeChanger`: sets the client's world clock, so everything that reads
//! it (the sky, its light, a clock) shows the chosen time.
use crate::interact;
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, double};
use mod_api::ClientHost;
use std::sync::Mutex;

#[derive(Default)]
struct State {
    active: bool,
    /// `oldTime`: the server's clock, to be put back.
    old: Option<i64>,
    /// Switched off outside a tick: put `old` back at the next one.
    restore: bool,
}

static STATE: Mutex<State> = Mutex::new(State { active: false, old: None, restore: false });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Whether the server's time packets are to be kept from the clock.
pub fn active() -> bool {
    state().active
}

/// The server's clock, from a time packet that was kept from it.
pub fn note_server_time(total: i64) {
    state().old = Some(total);
}

/// `onDeactivate`, from the client tick.
pub fn restore_tick() {
    let old = {
        let s = state();
        if !s.restore || s.active { None } else { s.old }
    };
    if let Some(old) = old
        && interact::clock(Some((old, 1.0))).is_some()
    {
        let mut s = state();
        s.restore = false;
        s.old = None;
    }
}

struct TimeChanger {
    time: Setting<f64>,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Render, "time-changer", "Makes you able to set a custom time."), TimeChanger::new);
}

impl TimeChanger {
    fn new(settings: &Settings) -> Self {
        let sg = settings.default_group();
        let time = sg.add(double("time", "The specified time to be set.", 0.0).slider(-20000, 20000));
        TimeChanger { time }
    }
}

impl Behaviour for TimeChanger {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let now = interact::clock(None);
        let mut s = state();
        s.active = true;
        // a restore still waiting keeps the server's time
        if !s.restore {
            s.old = now;
        }
        s.restore = false;
    }

    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        {
            let mut s = state();
            s.active = false;
            s.restore = s.old.is_some();
        }
        restore_tick();
    }

    fn tick_post(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let before = interact::clock(Some((self.time.get() as i64, 0.0)));
        let mut s = state();
        // switched on outside a tick: the first one still sees the server's clock
        if s.old.is_none() {
            s.old = before;
        }
    }

    fn game_left(&mut self, _: &Module, _: &mut dyn ClientHost) {
        state().old = None;
    }
}
