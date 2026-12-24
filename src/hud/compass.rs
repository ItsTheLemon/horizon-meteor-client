//! `systems.hud.elements.CompassHud`.
use super::renderer::HudRenderer;
use crate::settings::{Setting, SettingColor, Settings, boolean, color, double};
use crate::systems::hud::{self, Behaviour, Info, Late, Place, in_editor};
use std::f64::consts::PI;
use std::rc::Rc;

crate::meteor_enum!(
    pub enum Mode { Direction => "Direction", Axis => "Axis" }
);
struct Set {
    mode: Setting<Mode>,
    color_north: Setting<SettingColor>,
    color_other: Setting<SettingColor>,
    shadow: Setting<bool>,
    custom_scale: Setting<bool>,
    text_scale: Setting<f64>,
    compass_scale: Setting<f64>,
    background: Setting<bool>,
    background_color: Setting<SettingColor>,
}

fn set(settings: &Settings, calc: &Late) -> Set {
    let g_general = settings.default_group();
    let g_scale = settings.group("Scale");
    let g_background = settings.group("Background");
    let mode = g_general.add(Mode::setting("type", "Which type of direction information to show.", Mode::Axis));
    let color_north = g_general.add(color("color-north", "Color of north.", SettingColor::new(225, 45, 45)));
    let color_other = g_general.add(color("color-other", "Color of other directions.", SettingColor::new(255, 255, 255)));
    let shadow = g_general.add(boolean("shadow", "Text shadow.", false));
    let custom_scale = g_scale.add(boolean("custom-scale", "Apply custom scales to this hud element.", false).on_changed({ let calc = calc.clone(); move |_| calc.call() }));
    let text_scale = g_scale.add(double("text-scale", "Scale to use for the letters.", 1.0).visible({ let custom_scale = custom_scale.clone(); move || custom_scale.get() }).min(0.5).slider(0.5, 3));
    let compass_scale = g_scale.add(double("compass-scale", "Scale of the whole HUD element.", 1.0).visible({ let custom_scale = custom_scale.clone(); move || custom_scale.get() }).min(0.5).slider(0.5, 3).on_changed({ let calc = calc.clone(); move |_| calc.call() }));
    let background = g_background.add(boolean("background", "Displays background.", false));
    let background_color = g_background.add(color("background-color", "Color used for the background.", SettingColor::rgba(25, 25, 25, 50)).visible({ let background = background.clone(); move || background.get() }));
    Set { mode, color_north, color_other, shadow, custom_scale, text_scale, compass_scale, background, background_color }
}

struct Compass {
    set: Set,
    place: Rc<Place>,
}

/// `Direction` in Java's order, a quarter turn from one to the next.
const DIRECTIONS: [(&str, &str); 4] = [("N", "Z-"), ("W", "X-"), ("S", "Z+"), ("E", "X+")];

impl Behaviour for Compass {
    fn render(&mut self, r: &mut HudRenderer) {
        let [left, top, w, h] = self.place.rect();
        let (x, y) = (left + w / 2.0, top + h / 2.0);
        let general = hud::get().text_scale.get();
        let custom = self.set.custom_scale.get();
        let scale = if custom { self.set.compass_scale.get() } else { general } * 40.0;
        let text_scale = if custom { self.set.text_scale.get() } else { general };
        let (yaw, pitch) = if in_editor() {
            (180.0, 120.0)
        } else {
            let [yaw, pitch] = r.host.local_rotation().unwrap_or_default();
            (crate::interact::wrap_degrees(yaw) as f64, (pitch as f64 + 30.0).clamp(-90.0, 90.0))
        };
        let (yaw, pitch) = (yaw.to_radians(), pitch.to_radians());
        let shadow = self.set.shadow.get();
        for (i, (name, axis)) in DIRECTIONS.into_iter().enumerate() {
            let text = if self.set.mode.get() == Mode::Axis { axis } else { name };
            let pos = yaw + i as f64 * PI / 2.0;
            let color = if i == 0 { &self.set.color_north } else { &self.set.color_other };
            r.text(
                text,
                x + pos.sin() * scale - r.text_width(text, shadow, text_scale) / 2.0,
                y + pos.cos() * pitch.sin() * scale - r.text_height(shadow, text_scale) / 2.0,
                color.get(),
                shadow,
                text_scale,
            );
        }
        if self.set.background.get() {
            r.quad(left, top, w, h, self.set.background_color.get());
        }
    }
}

fn create(settings: &Settings, place: &Rc<Place>) -> Box<dyn Behaviour> {
    let calc = Late::default();
    let set = set(settings, &calc);
    let (custom, scale, at) = (set.custom_scale.clone(), set.compass_scale.clone(), place.clone());
    // also while the HUD itself is being made: its default is the text scale's
    calc.set(move || {
        let s = if custom.get() { scale.get() } else { hud::get().text_scale.get() };
        at.set_size(100.0 * s, 100.0 * s);
    });
    calc.call();
    Box::new(Compass { set, place: place.clone() })
}

pub fn info() -> Info {
    Info::new("compass", "Displays a compass.", create)
}
