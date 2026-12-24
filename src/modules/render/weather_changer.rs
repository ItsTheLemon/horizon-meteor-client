//! `systems.modules.render.WeatherChanger`. The levels this client draws are changed where the
//! sky reads them (`mixin/render/weather.rs`), so the server's weather packets need not be
//! swallowed and turning the module off shows the server's weather again.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, double};
use mod_api::ClientHost;
use crate::interact;
use std::sync::Mutex;

#[derive(Default)]
struct State {
    active: bool,
    /// `oldRainLevel`, `oldThunderLevel`: the server's weather, to be put back.
    old: Option<(f32, f32)>,
    /// Switched off outside a tick: put `old` back at the next one.
    restore: bool,
}

static STATE: Mutex<State> = Mutex::new(State { active: false, old: None, restore: false });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Whether the server's weather packets are to be kept from the level.
pub fn active() -> bool {
    state().active
}

/// A level from a weather packet that was kept from the level.
pub fn note_server_level(thunder: bool, value: f32) {
    let mut s = state();
    let old = s.old.get_or_insert((0.0, 0.0));
    if thunder { old.1 = value } else { old.0 = value }
}

/// `onDeactivate`, from the client tick.
pub fn restore_tick() {
    let old = {
        let s = state();
        if !s.restore || s.active { None } else { s.old }
    };
    if let Some(old) = old
        && interact::weather(Some(old)).is_some()
    {
        let mut s = state();
        s.restore = false;
        s.old = None;
    }
}

struct WeatherChanger {
    rain: Setting<f64>,
    thunder: Setting<f64>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "weather-changer", "Allows you to override the world's current weather."),
        |settings: &Settings| {
            let g = settings.default_group();
            WeatherChanger {
                rain: g.add(double("rain-level", "The specified rain level to be set.", 0.0).slider_min(0.0).slider_max(1.0)),
                thunder: g.add(
                    double("thunder-level", "The specified thunder level to be set.", 0.0).slider_min(0.0).slider_max(1.0),
                ),
            }
        },
    );
}

impl Behaviour for WeatherChanger {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let now = interact::weather(None);
        let mut s = state();
        s.active = true;
        // a restore still waiting keeps the server's weather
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
        let before = interact::weather(Some((self.rain.get() as f32, self.thunder.get() as f32)));
        let mut s = state();
        if s.old.is_none() {
            s.old = before;
        }
    }

    fn game_left(&mut self, _: &Module, _: &mut dyn ClientHost) {
        state().old = None;
    }
}
