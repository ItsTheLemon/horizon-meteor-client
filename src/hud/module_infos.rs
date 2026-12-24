//! `systems.hud.elements.ModuleInfosHud`.
use super::renderer::HudRenderer;
use crate::settings::{ListOf, Setting, SettingColor, Settings, boolean, color, list};
use crate::systems::hud::{Alignment, Behaviour, Info, Place};
use std::rc::Rc;

struct Set {
    modules: Setting<Vec<String>>,
    additional_info: Setting<bool>,
    text_shadow: Setting<bool>,
    module_color: Setting<SettingColor>,
    on_color: Setting<SettingColor>,
    off_color: Setting<SettingColor>,
    alignment: Setting<Alignment>,
}

fn set(settings: &Settings) -> Set {
    let g_general = settings.default_group();
    let modules = g_general.add(list(ListOf::Module, "modules", "Which modules to display", &["kill-aura", "crystal-aura", "anchor-aura", "bed-aura", "surround"]));
    let additional_info = g_general.add(boolean("additional-info", "Shows additional info from the module next to the name in the module info list.", true));
    let text_shadow = g_general.add(boolean("text-shadow", "Renders shadow behind text.", true));
    let module_color = g_general.add(color("module-color", "Module color.", SettingColor::new(255, 255, 255)));
    let on_color = g_general.add(color("on-color", "Color when module is on.", SettingColor::new(25, 225, 25)));
    let off_color = g_general.add(color("off-color", "Color when module is off.", SettingColor::new(225, 25, 25)));
    let alignment = g_general.add(Alignment::setting("alignment", "Horizontal alignment.", Alignment::Auto));
    Set { modules, additional_info, text_shadow, module_color, on_color, off_color, alignment }
}

struct ModuleInfos {
    set: Set,
    place: Rc<Place>,
}

impl Behaviour for ModuleInfos {
    fn render(&mut self, r: &mut HudRenderer) {
        let [left, mut y, w, _] = self.place.rect();
        let (shadow, scale) = (self.set.text_shadow.get(), r.default_scale());
        let color = self.set.module_color.get();
        let modules: Vec<_> = self.set.modules.with(|m| m.iter().filter_map(|n| crate::modules::get(n)).collect());
        // measured without the shadow, as in Java
        let line = r.text_height(false, scale);
        if modules.is_empty() {
            r.text("Module Info", left, y, color, shadow, scale);
            return self.place.set_size(r.text_width("Module Info", false, scale), line);
        }
        let space = r.text_width(" ", false, scale);
        let (mut width, mut height) = (0.0_f64, 0.0);
        for (i, m) in modules.iter().enumerate() {
            let on = m.is_active();
            let info = (on && self.set.additional_info.get())
                .then(|| m.behaviour.try_borrow().ok()?.info_string())
                .flatten();
            let text = info.unwrap_or_else(|| if on { "ON" } else { "OFF" }.to_owned());
            let own = r.text_width(&m.title, false, scale) + space + r.text_width(&text, false, scale);
            let x = left + self.place.align_x(w, own, self.set.alignment.get());
            let x = r.text(&m.title, x, y, color, shadow, scale);
            let state = if on { &self.set.on_color } else { &self.set.off_color };
            r.text(&text, x + space, y, state.get(), shadow, scale);
            y += line + 2.0;
            width = width.max(own);
            height += line + if i > 0 { 2.0 } else { 0.0 };
        }
        self.place.set_size(width, height);
    }
}

fn create(settings: &Settings, place: &Rc<Place>) -> Box<dyn Behaviour> {
    Box::new(ModuleInfos { set: set(settings), place: place.clone() })
}

pub fn info() -> Info {
    Info::new("module-infos", "Displays if selected modules are enabled or disabled.", create)
}
