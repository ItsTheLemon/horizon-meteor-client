//! `systems.hud.elements.ArmorHud`.
use super::renderer::HudRenderer;
use crate::gui::font::Writer;
use crate::settings::{Setting, SettingColor, Settings, boolean, color, double};
use crate::systems::hud::{self, Behaviour, Info, Late, Place, in_editor};
use mod_api::{EquipmentSlot, ItemStack};
use std::rc::Rc;

crate::meteor_enum!(
    pub enum Durability { None => "None", Bar => "Bar", Total => "Total", Percentage => "Percentage" }
);
crate::meteor_enum!(
    pub enum Orientation { Horizontal => "Horizontal", Vertical => "Vertical" }
);
struct Set {
    orientation: Setting<Orientation>,
    flip_order: Setting<bool>,
    show_empty: Setting<bool>,
    durability: Setting<Durability>,
    durability_color: Setting<SettingColor>,
    durability_shadow: Setting<bool>,
    custom_scale: Setting<bool>,
    scale: Setting<f64>,
    background: Setting<bool>,
    background_color: Setting<SettingColor>,
}

fn set(settings: &Settings, calc: &Late) -> Set {
    let g_general = settings.default_group();
    let g_durability = settings.group("Durability");
    let g_scale = settings.group("Scale");
    let g_background = settings.group("Background");
    let orientation = g_general.add(Orientation::setting("orientation", "How to display armor.", Orientation::Horizontal).on_changed({ let calc = calc.clone(); move |_| calc.call() }));
    let flip_order = g_general.add(boolean("flip-order", "Flips the order of armor items.", true));
    let show_empty = g_general.add(boolean("show-empty", "Renders barrier icons for empty slots.", false));
    let durability = g_durability.add(Durability::setting("durability", "How to display armor durability.", Durability::Bar).on_changed({ let calc = calc.clone(); move |_| calc.call() }));
    let durability_color = g_durability.add(color("durability-color", "Color of the text.", SettingColor::new(255, 255, 255)).visible({ let durability = durability.clone(); move || durability.get() == Durability::Total || durability.get() == Durability::Percentage }));
    let durability_shadow = g_durability.add(boolean("durability-shadow", "Text shadow.", true).visible({ let durability = durability.clone(); move || durability.get() == Durability::Total || durability.get() == Durability::Percentage }));
    let custom_scale = g_scale.add(boolean("custom-scale", "Applies a custom scale to this hud element.", false).on_changed({ let calc = calc.clone(); move |_| calc.call() }));
    let scale = g_scale.add(double("scale", "Custom scale.", 2.0).visible({ let custom_scale = custom_scale.clone(); move || custom_scale.get() }).min(0.5).slider(0.5, 3).on_changed({ let calc = calc.clone(); move |_| calc.call() }));
    let background = g_background.add(boolean("background", "Displays background.", false));
    let background_color = g_background.add(color("background-color", "Color used for the background.", SettingColor::rgba(25, 25, 25, 50)).visible({ let background = background.clone(); move || background.get() }));
    Set { orientation, flip_order, show_empty, durability, durability_color, durability_shadow, custom_scale, scale, background, background_color }
}

struct Armor {
    set: Set,
    place: Rc<Place>,
}

const SLOTS: [(EquipmentSlot, &str); 4] = [
    (EquipmentSlot::Head, "minecraft:netherite_helmet"),
    (EquipmentSlot::Chest, "minecraft:netherite_chestplate"),
    (EquipmentSlot::Legs, "minecraft:netherite_leggings"),
    (EquipmentSlot::Feet, "minecraft:netherite_boots"),
];

impl Armor {
    fn scale(&self) -> f64 {
        if self.set.custom_scale.get() { self.set.scale.get() } else { *self.set.scale.default_value() }
    }
    fn item(&self, r: &HudRenderer, (slot, shown): (EquipmentSlot, &str)) -> Option<ItemStack> {
        if in_editor() {
            return super::display(r.host, shown);
        }
        let me = crate::utils::player_entity(r.host)?;
        let worn = crate::mobs::equipment(r.host, me, slot);
        if worn.is_none() && self.set.show_empty.get() { super::display(r.host, "minecraft:barrier") } else { worn }
    }
}

impl Behaviour for Armor {
    fn render(&mut self, r: &mut HudRenderer) {
        let mut armor = SLOTS.map(|s| self.item(r, s));
        if !self.set.flip_order.get() {
            armor.reverse();
        }
        let [x, y, w, h] = self.place.rect();
        if self.set.background.get() && armor.iter().any(Option::is_some) {
            r.quad(x, y, w, h, self.set.background_color.get());
        }
        let (scale, durability) = (self.scale() as f32 as f64, self.set.durability.get());
        let vertical = self.set.orientation.get() == Orientation::Vertical;
        let (color, shadow) = (self.set.durability_color.get(), self.set.durability_shadow.get());
        r.post(move |r| {
            let text = matches!(durability, Durability::Total | Durability::Percentage);
            // always the game's own font
            let writer = Writer::Vanilla(hud::get().text_scale.get() * 2.0);
            for (position, stack) in armor.iter().enumerate() {
                let along = position as f64 * 18.0 * scale;
                let at = if vertical { [x, y + along] } else { [x + along, y] };
                let Some(stack) = stack else { continue };
                let max = crate::inv::max_damage(r.host, stack);
                r.item(Some(stack), at[0] as i32, at[1] as i32, scale as f32, max > 0 && durability == Durability::Bar, None);
                if !text || max == 0 {
                    continue;
                }
                let left = max as i32 - stack.damage() as i32;
                let message = if durability == Durability::Total {
                    left.to_string()
                } else {
                    crate::starscript::java_round((left as f32 * 100.0 / max as f32) as f64).to_string()
                };
                let (tw, th) = (writer.width(&message, shadow), writer.height(shadow));
                let at = if vertical {
                    [x + 8.0 * scale - tw / 2.0, y + along + (18.0 * scale - th)]
                } else {
                    [x + along + 8.0 * scale - tw / 2.0, y + (h - th)]
                };
                r.write(&writer, &message, at[0], at[1], color, shadow);
            }
        });
    }
}

fn create(settings: &Settings, place: &Rc<Place>) -> Box<dyn Behaviour> {
    let calc = Late::default();
    let set = set(settings, &calc);
    let orientation = set.orientation.clone();
    super::sized(&calc, place, &set.custom_scale, &set.scale, move || {
        if orientation.get() == Orientation::Vertical { [16.0, 72.0] } else { [72.0, 16.0] }
    });
    Box::new(Armor { set, place: place.clone() })
}

pub fn info() -> Info {
    Info::new("armor", "Displays your armor.", create)
}
