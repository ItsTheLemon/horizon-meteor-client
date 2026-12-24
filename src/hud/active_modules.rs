//! `systems.hud.elements.ActiveModulesHud`.
use super::renderer::{HudRenderer, WHITE};
use crate::module::Module;
use crate::renderer::Color;
use crate::settings::color::hsb_to_rgb;
use crate::settings::{ListOf, Setting, SettingColor, Settings, boolean, color, double, int, list};
use crate::systems::hud::{self, Alignment, Behaviour, Info, Place, in_editor};
use std::rc::Rc;

crate::meteor_enum!(
    pub enum Sort { Alphabetical => "Alphabetical", Biggest => "Biggest", Smallest => "Smallest" }
);
crate::meteor_enum!(
    pub enum ColorMode { Flat => "Flat", Random => "Random", Rainbow => "Rainbow" }
);
struct Set {
    sort: Setting<Sort>,
    hidden_modules: Setting<Vec<String>>,
    active_info: Setting<bool>,
    show_keybind: Setting<bool>,
    shadow: Setting<bool>,
    outlines: Setting<bool>,
    outline_width: Setting<i32>,
    alignment: Setting<Alignment>,
    color_mode: Setting<ColorMode>,
    flat_color: Setting<SettingColor>,
    rainbow_speed: Setting<f64>,
    rainbow_spread: Setting<f64>,
    rainbow_saturation: Setting<f64>,
    rainbow_brightness: Setting<f64>,
    module_info_color: Setting<SettingColor>,
    custom_scale: Setting<bool>,
    scale: Setting<f64>,
    background: Setting<bool>,
    background_color: Setting<SettingColor>,
}

fn set(settings: &Settings) -> Set {
    let g_general = settings.default_group();
    let g_color = settings.group("Color");
    let g_scale = settings.group("Scale");
    let g_background = settings.group("Background");
    let sort = g_general.add(Sort::setting("sort", "How to sort active modules.", Sort::Biggest));
    let hidden_modules = g_general.add(list(ListOf::Module, "hidden-modules", "Which modules not to show in the list.", &[]));
    let active_info = g_general.add(boolean("module-info", "Shows info from the module next to the name in the active modules list.", true));
    let show_keybind = g_general.add(boolean("show-keybind", "Shows the module's keybind next to its name.", false));
    let shadow = g_general.add(boolean("shadow", "Renders shadow behind text.", true));
    let outlines = g_general.add(boolean("outlines", "Whether or not to render outlines", false));
    let outline_width = g_general.add(int("outline-width", "Outline width", 2).min(1).slider_min(1).visible({ let outlines = outlines.clone(); move || outlines.get() }));
    let alignment = g_general.add(Alignment::setting("alignment", "Horizontal alignment.", Alignment::Auto));
    let color_mode = g_color.add(ColorMode::setting("color-mode", "What color to use for active modules.", ColorMode::Rainbow));
    let flat_color = g_color.add(color("flat-color", "Color for flat color mode.", SettingColor::new(225, 25, 25)).visible({ let color_mode = color_mode.clone(); move || color_mode.get() == ColorMode::Flat }));
    let rainbow_speed = g_color.add(double("rainbow-speed", "Rainbow speed of rainbow color mode.", 0.05).slider_min(0.01).slider_max(0.2).decimal_places(4).visible({ let color_mode = color_mode.clone(); move || color_mode.get() == ColorMode::Rainbow }));
    let rainbow_spread = g_color.add(double("rainbow-spread", "Rainbow spread of rainbow color mode.", 0.01).slider_min(0.001).slider_max(0.05).decimal_places(4).visible({ let color_mode = color_mode.clone(); move || color_mode.get() == ColorMode::Rainbow }));
    let rainbow_saturation = g_color.add(double("rainbow-saturation", "", 1.0).slider(0.0, 1.0).visible({ let color_mode = color_mode.clone(); move || color_mode.get() == ColorMode::Rainbow }));
    let rainbow_brightness = g_color.add(double("rainbow-brightness", "", 1.0).slider(0.0, 1.0).visible({ let color_mode = color_mode.clone(); move || color_mode.get() == ColorMode::Rainbow }));
    let module_info_color = g_color.add(color("module-info-color", "Color of module info text.", SettingColor::new(175, 175, 175)).visible({ let active_info = active_info.clone(); move || active_info.get() }));
    let custom_scale = g_scale.add(boolean("custom-scale", "Applies a custom scale to this hud element.", false));
    let scale = g_scale.add(double("scale", "Custom scale.", 1.0).visible({ let custom_scale = custom_scale.clone(); move || custom_scale.get() }).min(0.5).slider(0.5, 3));
    let background = g_background.add(boolean("background", "Displays background.", false));
    let background_color = g_background.add(color("background-color", "Color used for the background.", SettingColor::rgba(25, 25, 25, 50)).visible({ let background = background.clone(); move || background.get() }));
    Set { sort, hidden_modules, active_info, show_keybind, shadow, outlines, outline_width, alignment, color_mode, flat_color, rainbow_speed, rainbow_spread, rainbow_saturation, rainbow_brightness, module_info_color, custom_scale, scale, background, background_color }
}

struct ActiveModules {
    set: Set,
    place: Rc<Place>,
    modules: Vec<Rc<Module>>,
    hue1: f64,
    hue2: f64,
    last_x: f64,
    empty_space: f64,
    prev_length: f64,
    /// `None`: the rainbow colour, one object in Java, so it already has its new value.
    prev_color: Option<Color>,
}

fn info_string(m: &Module) -> Option<String> {
    m.behaviour.try_borrow().ok()?.info_string()
}

impl ActiveModules {
    fn scale(&self) -> f64 {
        if self.set.custom_scale.get() { self.set.scale.get() } else { hud::get().text_scale.get() }
    }
    fn keybind(&self, m: &Module) -> Option<String> {
        let bind = m.keybind.borrow();
        (self.set.show_keybind.get() && bind.is_set()).then(|| format!(" [{bind}]"))
    }
    fn module_width(&self, r: &HudRenderer, m: &Module) -> f64 {
        let width = |text: &str| r.text_width(text, self.set.shadow.get(), self.scale());
        let mut w = width(&m.title);
        if let Some(bind) = self.keybind(m) {
            w += width(&bind);
        }
        if let Some(info) = self.set.active_info.get().then(|| info_string(m)).flatten() {
            w += width(" ") + width(&info);
        }
        w
    }
    fn render_module(&mut self, r: &mut HudRenderer, index: usize, x: f64, y: f64) {
        let m = self.modules[index].clone();
        let (shadow, scale) = (self.set.shadow.get(), self.scale());
        let mode = self.set.color_mode.get();
        let color = match mode {
            ColorMode::Flat => self.set.flat_color.get(),
            ColorMode::Random => Color::new(m.color[0], m.color[1], m.color[2]),
            ColorMode::Rainbow => {
                self.hue2 += self.set.rainbow_spread.get();
                let (s, b) = (self.set.rainbow_saturation.get(), self.set.rainbow_brightness.get());
                let [r, g, b] = hsb_to_rgb(self.hue2 as f32, s as f32, b as f32);
                Color::new(r, g, b)
            }
        };
        r.text(&m.title, x, y, color, shadow, scale);
        let text_height = r.text_height(shadow, scale);
        let mut length = r.text_width(&m.title, shadow, scale);
        let info_color = self.set.module_info_color.get();
        if let Some(bind) = self.keybind(&m) {
            r.text(&bind, x + length, y, info_color, shadow, scale);
            length += r.text_width(&bind, shadow, scale);
        }
        if let Some(info) = self.set.active_info.get().then(|| info_string(&m)).flatten() {
            r.text(&info, x + length + self.empty_space, y, info_color, shadow, scale);
            length += self.empty_space + r.text_width(&info, shadow, scale);
        }
        let (mut start, mut height) = (y, text_height);
        if self.set.outlines.get() {
            let prev = self.prev_color.unwrap_or(color);
            let (o, c) = (self.set.outline_width.get() as f64, [prev, prev, color, color]);
            if index == 0 {
                start -= 2.0;
                height += 2.0;
                r.quad4(x - 2.0 - o, start - o, length + 4.0 + 2.0 * o, o, c);
            } else {
                // between two lines, on both sides
                let (last, left) = (self.last_x, self.last_x.min(x));
                let right = (last + self.prev_length).min(x + length);
                let top = if last.max(x) == x { y } else { y - o };
                r.quad4(left - 2.0 - o, top, (last.max(x) - 2.0) - (left - 2.0 - o), o, c);
                let top = if right == x + length { y } else { y - o };
                let end = (last + self.prev_length).max(x + length) + 2.0 + o;
                r.quad4(right + 2.0, top, end - (right + 2.0), o, c);
            }
            if index == self.modules.len() - 1 {
                height += 2.0;
                r.quad4(x - 2.0 - o, start + height, length + 4.0 + 2.0 * o, o, c);
            }
            r.quad4(x - 2.0 - o, start, o, height, c);
            r.quad4(x + length + 2.0, start, o, height, c);
        }
        if self.set.background.get() {
            r.quad(x - 2.0, start, length + 4.0, height, self.set.background_color.get());
        }
        self.prev_length = length;
        self.prev_color = (mode != ColorMode::Rainbow).then_some(color);
    }
}

impl Behaviour for ActiveModules {
    fn tick(&mut self, r: &HudRenderer) {
        self.modules = crate::modules::active();
        let modules = &mut self.modules;
        self.set.hidden_modules.with(|hidden| modules.retain(|m| !hidden.iter().any(|h| h == m.info.name)));
        let (shadow, scale) = (self.set.shadow.get(), self.scale());
        let line = r.text_height(shadow, scale);
        if self.modules.is_empty() {
            if in_editor() {
                self.place.set_size(r.text_width("Active Modules", shadow, scale), line);
            }
            return;
        }
        let mut sorted: Vec<_> = self.modules.iter().map(|m| (self.module_width(r, m), m.clone())).collect();
        match self.set.sort.get() {
            Sort::Alphabetical => sorted.sort_by(|a, b| a.1.title.cmp(&b.1.title)),
            Sort::Biggest => sorted.sort_by(|a, b| b.0.total_cmp(&a.0)),
            Sort::Smallest => sorted.sort_by(|a, b| a.0.total_cmp(&b.0)),
        }
        let width = sorted.iter().fold(0.0, |w: f64, m| w.max(m.0));
        self.place.set_size(width, sorted.iter().map(|_| line).sum());
        self.modules = sorted.into_iter().map(|m| m.1).collect();
    }
    fn render(&mut self, r: &mut HudRenderer) {
        let [x, mut y, w, _] = self.place.rect();
        let (shadow, scale) = (self.set.shadow.get(), self.scale());
        if self.modules.is_empty() {
            if in_editor() {
                r.text("Active Modules", x, y, WHITE, shadow, scale);
            }
            return;
        }
        self.hue1 += self.set.rainbow_speed.get() * r.delta;
        if self.hue1 > 1.0 {
            self.hue1 -= 1.0;
        } else if self.hue1 < -1.0 {
            self.hue1 += 1.0;
        }
        self.hue2 = self.hue1;
        self.last_x = x;
        self.empty_space = r.text_width(" ", shadow, scale);
        for i in 0..self.modules.len() {
            let width = self.module_width(r, &self.modules[i]);
            let offset = self.place.align_x(w, width, self.set.alignment.get());
            self.render_module(r, i, x + offset, y);
            self.last_x = x + offset;
            y += r.text_height(shadow, scale);
        }
    }
}

fn create(settings: &Settings, place: &Rc<Place>) -> Box<dyn Behaviour> {
    Box::new(ActiveModules {
        set: set(settings),
        place: place.clone(),
        modules: Vec::new(),
        hue1: 0.0,
        hue2: 0.0,
        last_x: 0.0,
        empty_space: 0.0,
        prev_length: 0.0,
        prev_color: Some(WHITE),
    })
}

pub fn info() -> Info {
    Info::new("active-modules", "Displays your active modules.", create)
}
