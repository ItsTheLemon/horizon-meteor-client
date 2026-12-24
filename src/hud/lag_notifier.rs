//! `systems.hud.elements.LagNotifierHud`.
use super::renderer::HudRenderer;
use crate::settings::{Setting, SettingColor, Settings, boolean, color, double};
use crate::systems::hud::{self, Behaviour, Info, Place, in_editor};
use crate::systems::trackers;
use std::rc::Rc;

struct Set {
    shadow: Setting<bool>,
    text_color: Setting<SettingColor>,
    color1: Setting<SettingColor>,
    color2: Setting<SettingColor>,
    color3: Setting<SettingColor>,
    custom_scale: Setting<bool>,
    scale: Setting<f64>,
    background: Setting<bool>,
    background_color: Setting<SettingColor>,
}

fn set(settings: &Settings) -> Set {
    let g_general = settings.default_group();
    let g_scale = settings.group("Scale");
    let g_background = settings.group("Background");
    let shadow = g_general.add(boolean("shadow", "Text shadow.", true));
    let text_color = g_general.add(color("text-color", "A.", SettingColor::new(255, 255, 255)));
    let color1 = g_general.add(color("color-1", "First color.", SettingColor::new(255, 255, 5)));
    let color2 = g_general.add(color("color-2", "Second color.", SettingColor::new(235, 158, 52)));
    let color3 = g_general.add(color("color-3", "Third color.", SettingColor::new(225, 45, 45)));
    let custom_scale = g_scale.add(boolean("custom-scale", "Applies a custom scale to this hud element.", false));
    let scale = g_scale.add(double("scale", "Custom scale.", 1.0).visible({ let custom_scale = custom_scale.clone(); move || custom_scale.get() }).min(0.5).slider(0.5, 3));
    let background = g_background.add(boolean("background", "Displays background.", false));
    let background_color = g_background.add(color("background-color", "Color used for the background.", SettingColor::rgba(25, 25, 25, 50)).visible({ let background = background.clone(); move || background.get() }));
    Set { shadow, text_color, color1, color2, color3, custom_scale, scale, background, background_color }
}

struct LagNotifier {
    set: Set,
    place: Rc<Place>,
}

impl LagNotifier {
    fn scale(&self) -> f64 {
        if self.set.custom_scale.get() { self.set.scale.get() } else { hud::get().text_scale.get() }
    }
}

impl Behaviour for LagNotifier {
    fn render(&mut self, r: &mut HudRenderer) {
        let since = trackers::time_since_last_tick();
        let editor = in_editor();
        if since < 1.1 && !editor {
            return;
        }
        let color = if editor || since > 10.0 {
            &self.set.color3
        } else if since > 3.0 {
            &self.set.color2
        } else {
            &self.set.color1
        };
        let info = if editor { "10.2".to_owned() } else { crate::utils::fixed(since as f64, 1) };
        let [x, y, ..] = self.place.rect();
        let (shadow, scale) = (self.set.shadow.get(), self.scale());
        let end = r.text("Time since last tick ", x, y, self.set.text_color.get(), shadow, scale);
        let end = r.text(&info, end, y, color.get(), shadow, scale);
        self.place.set_size(end - x, r.text_height(shadow, scale));
        if self.set.background.get() {
            let [x, y, w, h] = self.place.rect();
            r.quad(x, y, w, h, self.set.background_color.get());
        }
    }
}

fn create(settings: &Settings, place: &Rc<Place>) -> Box<dyn Behaviour> {
    Box::new(LagNotifier { set: set(settings), place: place.clone() })
}

pub fn info() -> Info {
    Info::new("lag-notifier", "Displays if the server is lagging in ticks.", create)
}
