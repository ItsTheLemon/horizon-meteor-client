//! `systems.hud.elements.ItemHud`.
use super::renderer::{GRAY, HudRenderer};
use crate::settings::{ListOf, Setting, SettingColor, Settings, boolean, color, double, id};
use crate::systems::hud::{Behaviour, Info, Late, Place, in_editor};
use mod_api::ItemStack;
use std::rc::Rc;

crate::meteor_enum!(
    pub enum NoneMode { HideItem => "Hide Item", HideCount => "Hide Count", ShowCount => "Show Count" }
);
struct Set {
    item: Setting<String>,
    none_mode: Setting<NoneMode>,
    custom_scale: Setting<bool>,
    scale: Setting<f64>,
    background: Setting<bool>,
    background_color: Setting<SettingColor>,
}

fn set(settings: &Settings, calc: &Late) -> Set {
    let g_general = settings.default_group();
    let g_scale = settings.group("Scale");
    let g_background = settings.group("Background");
    let item = g_general.add(id(ListOf::Item, "item", "Item to display", "minecraft:totem_of_undying"));
    let none_mode = g_general.add(NoneMode::setting("none-mode", "How to render the item when you don't have the specified item in your inventory.", NoneMode::HideCount));
    let custom_scale = g_scale.add(boolean("custom-scale", "Applies a custom scale to this hud element.", false).on_changed({ let calc = calc.clone(); move |_| calc.call() }));
    let scale = g_scale.add(double("scale", "Custom scale.", 2.0).visible({ let custom_scale = custom_scale.clone(); move || custom_scale.get() }).min(0.5).slider(0.5, 3).on_changed({ let calc = calc.clone(); move |_| calc.call() }));
    let background = g_background.add(boolean("background", "Displays background.", false));
    let background_color = g_background.add(color("background-color", "Color used for the background.", SettingColor::rgba(25, 25, 25, 50)).visible({ let background = background.clone(); move || background.get() }));
    Set { item, none_mode, custom_scale, scale, background, background_color }
}

struct Item {
    set: Set,
    place: Rc<Place>,
}

impl Item {
    fn scale(&self) -> f64 {
        if self.set.custom_scale.get() { self.set.scale.get() } else { *self.set.scale.default_value() }
    }
}

impl Behaviour for Item {
    fn render(&mut self, r: &mut HudRenderer) {
        let id = self.set.item.get();
        let found = crate::inv::find(r.host, &|s| crate::inv::is(r.host, s, &id));
        let [x, y, w, h] = self.place.rect();
        let mode = self.set.none_mode.get();
        let empty = found.count <= 0;
        if mode == NoneMode::HideItem && empty {
            if in_editor() {
                r.line(x, y, x + w, y + h, GRAY);
                r.line(x, y + h, x + w, y, GRAY);
            }
        } else {
            let stack = crate::inv::key(r.host, &id).and_then(|k| ItemStack::new(k, found.count.max(1) as u32));
            let scale = self.scale() as f32;
            r.post(move |r| {
                let none = (empty && mode == NoneMode::ShowCount).then_some("0");
                r.item(stack.as_ref(), x as i32, y as i32, scale, true, none);
            });
        }
        if self.set.background.get() {
            r.quad(x, y, w, h, self.set.background_color.get());
        }
    }
}

fn create(settings: &Settings, place: &Rc<Place>) -> Box<dyn Behaviour> {
    let calc = Late::default();
    let set = set(settings, &calc);
    super::sized(&calc, place, &set.custom_scale, &set.scale, || [17.0, 17.0]);
    Box::new(Item { set, place: place.clone() })
}

pub fn info() -> Info {
    Info::new("item", "Displays the item count.", create)
}
