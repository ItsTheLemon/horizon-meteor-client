//! `systems.modules.render.Zoom`. The zoom eases out after the module is turned off, so its state
//! lives here and `lib.rs` asks it every frame.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, double};
use mod_api::{ClientHost, ClientOption, ClientOptionValue};
use std::cell::RefCell;
use std::time::Instant;

#[derive(Clone)]
struct Values {
    zoom: Setting<f64>,
    scroll: Setting<f64>,
    smooth: Setting<bool>,
    cinematic: Setting<bool>,
    hide_hud: Setting<bool>,
    hands: Setting<bool>,
}

#[derive(Default)]
struct State {
    values: Option<Values>,
    active: bool,
    /// `enabled`: the options still have to be put back.
    enabled: bool,
    cinematic_before: bool,
    sensitivity_before: f32,
    value: f64,
    time: f64,
    frame: Option<Instant>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

struct Zoom;

pub fn register() {
    crate::modules::add(Info::new(Category::Render, "zoom", "Zooms your view."), Zoom::new);
}

impl Zoom {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let zoom = g.add(double("zoom", "How much to zoom.", 6.0).min(1));
        let scroll = g.add(
            double("scroll-sensitivity", "Allows you to change zoom value using scroll wheel. 0 to disable.", 1.0).min(0),
        );
        let smooth = g.add(boolean("smooth", "Smooth transition.", true));
        let cinematic = g.add(boolean("cinematic", "Enables cinematic camera.", false));
        let hide_hud = g.add(boolean("hide-HUD", "Whether or not to hide the Minecraft HUD.", false));
        let h = hide_hud.clone();
        let hands = g.add(boolean("show-hands", "Whether or not to render your hands.", false).visible(move || !h.get()));
        STATE.with_borrow_mut(|s| s.values = Some(Values { zoom, scroll, smooth, cinematic, hide_hud, hands }));
        Zoom
    }
}

fn scaling(s: &State) -> f64 {
    let t = s.time;
    let delta = if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 };
    1.0 + delta * (s.value - 1.0)
}

/// `Zoom.getScaling()`: what nametags grow by while zooming.
pub fn current_scaling() -> f64 {
    STATE.with_borrow(|s| if s.values.is_some() { scaling(s) } else { 1.0 })
}

/// `GetFovEvent`.
pub fn modify_fov(fov: &mut f32) {
    STATE.with_borrow(|s| {
        if s.enabled {
            *fov /= scaling(s) as f32;
        }
    });
}

pub fn hides_hud() -> bool {
    STATE.with_borrow(|s| s.active && s.values.as_ref().is_some_and(|v| v.hide_hud.get()))
}

pub fn hides_hands() -> bool {
    STATE.with_borrow(|s| s.active && s.values.as_ref().is_some_and(|v| !v.hands.get()))
}

/// `Render3DEvent`, also while easing out.
pub fn frame() {
    STATE.with_borrow_mut(|s| {
        let now = Instant::now();
        let dt = s.frame.replace(now).map_or(0.0, |f| now.duration_since(f).as_secs_f64().min(0.1));
        if !s.enabled {
            return;
        }
        if !s.values.as_ref().is_some_and(|v| v.smooth.get()) {
            s.time = if s.active { 1.0 } else { 0.0 };
            return;
        }
        s.time = (s.time + if s.active { dt * 5.0 } else { -dt * 5.0 }).clamp(0.0, 1.0);
    });
}

/// `TickEvent.Post`, also while easing out.
pub fn tick(host: &mut dyn ClientHost) {
    let Some(v) = STATE.with_borrow(|s| if s.enabled { s.values.clone() } else { None }) else { return };
    let (before, sensitivity, scale, time, cinematic_before) =
        STATE.with_borrow(|s| (s.sensitivity_before, v.cinematic.get(), scaling(s), s.time, s.cinematic_before));
    crate::interact::set_smooth_camera(sensitivity);
    if !v.cinematic.get() {
        let value = before / (scale * 0.5).max(1.0) as f32;
        let _ = host.set_client_option(ClientOption::Sensitivity, ClientOptionValue::Float(value.into()));
    }
    if time == 0.0 {
        STATE.with_borrow_mut(|s| s.enabled = false);
        crate::interact::set_smooth_camera(cinematic_before);
        let _ = host.set_client_option(ClientOption::Sensitivity, ClientOptionValue::Float(before.into()));
    }
}

impl Behaviour for Zoom {
    fn on_activate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let sensitivity = host.input_options().sensitivity;
        let cinematic = crate::interact::smooth_camera();
        STATE.with_borrow_mut(|s| {
            s.active = true;
            if s.enabled {
                return;
            }
            s.cinematic_before = cinematic;
            s.sensitivity_before = sensitivity;
            s.value = s.values.as_ref().map_or(6.0, |v| v.zoom.get());
            s.time = 0.001;
            s.enabled = true;
        });
    }

    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        STATE.with_borrow_mut(|s| s.active = false);
    }

    fn mouse_scrolling(&mut self, _: &Module, host: &dyn ClientHost, scroll: f64) -> bool {
        if crate::screen_id(host).is_some() {
            return false;
        }
        STATE.with_borrow_mut(|s| {
            let sensitivity = s.values.as_ref().map_or(0.0, |v| v.scroll.get());
            if sensitivity <= 0.0 {
                return false;
            }
            s.value = (s.value + scroll * 0.25 * (sensitivity * s.value)).max(1.0);
            true
        })
    }
}
