//! `systems.hud.elements.InventoryHud`.
use super::renderer::HudRenderer;
use crate::modules::render::better_tooltips::container_of;
use crate::renderer::{Color, rgba};
use crate::settings::{Setting, SettingColor, Settings, boolean, color, double};
use crate::systems::hud::{Behaviour, Info, Late, Place, in_editor};
use mod_api::ItemStack;
use std::rc::Rc;

/// Three rows of slots in a frame, put together from the game's own container picture: how far down
/// each strip goes, where it is in the picture (256 by 256) and its height. 176 wide.
pub const CONTAINER: &str = "minecraft:textures/gui/container/shulker_box.png";
pub const CONTAINER_STRIPS: [[i32; 3]; 3] = [[0, 0, 7], [7, 84, 54], [61, 160, 6]];
const PREVIEW_ITEMS: [&str; 3] = ["minecraft:obsidian", "minecraft:end_crystal", "minecraft:golden_apple"];

crate::meteor_enum!(
    pub enum Background { None => "None", Texture => "Texture", Outline => "Outline", Flat => "Flat" }
);
struct Set {
    containers: Setting<bool>,
    custom_scale: Setting<bool>,
    scale: Setting<f64>,
    background: Setting<Background>,
    background_color: Setting<SettingColor>,
}

fn set(settings: &Settings, calc: &Late) -> Set {
    let g_general = settings.default_group();
    let g_scale = settings.group("Scale");
    let g_background = settings.group("Background");
    let containers = g_general.add(boolean("containers", "Shows the contents of a container when holding them.", false));
    let custom_scale = g_scale.add(boolean("custom-scale", "Applies a custom scale to this hud element.", false).on_changed({ let calc = calc.clone(); move |_| calc.call() }));
    let scale = g_scale.add(double("scale", "Custom scale.", 2.0).visible({ let custom_scale = custom_scale.clone(); move || custom_scale.get() }).min(0.5).slider(0.5, 3).on_changed({ let calc = calc.clone(); move |_| calc.call() }));
    let background = g_background.add(Background::setting("background", "Background of inventory viewer.", Background::Texture).on_changed({ let calc = calc.clone(); move |_| calc.call() }));
    let background_color = g_background.add(color("background-color", "Color used for the background.", SettingColor::new(255, 255, 255)).visible({ let background = background.clone(); move || background.get() != Background::None }));
    Set { containers, custom_scale, scale, background, background_color }
}

struct Inventory {
    set: Set,
    place: Rc<Place>,
}

/// The size of a background without its scale.
fn size(b: Background) -> [f64; 2] {
    if b == Background::Texture { [176.0, 67.0] } else { [162.0, 54.0] }
}

impl Inventory {
    fn scale(&self) -> f64 {
        if self.set.custom_scale.get() { self.set.scale.get() } else { *self.set.scale.default_value() }
    }
    fn container(&self, r: &HudRenderer) -> Option<(Vec<Option<ItemStack>>, Color)> {
        if in_editor() || !self.set.containers.get() {
            return None;
        }
        let held = [crate::inv::off_hand(r.host), crate::inv::main_hand(r.host)];
        held.into_iter().flatten().find_map(|s| container_of(r.host, &s))
    }
}

/// The slots' edges alone.
fn outline(r: &mut HudRenderer, x: f64, y: f64, s: f64, color: Color) {
    let tint = |v: i32| rgba(color.r * v / 255, color.g * v / 255, color.b * v / 255, color.a);
    let (dark, light) = (tint(55), tint(255));
    for slot in 0..27 {
        let [x, y] = [x + f64::from(slot % 9) * 18.0 * s, y + f64::from(slot / 9) * 18.0 * s];
        r.quad(x, y, 17.0 * s, s, dark);
        r.quad(x, y + s, s, 16.0 * s, dark);
        r.quad(x + 17.0 * s, y + s, s, 17.0 * s, light);
        r.quad(x + s, y + 17.0 * s, 16.0 * s, s, light);
    }
}

impl Behaviour for Inventory {
    fn render(&mut self, r: &mut HudRenderer) {
        let [x, y, w, h] = self.place.rect();
        let (background, scale) = (self.set.background.get(), self.scale());
        let container = self.container(r);
        let color = container.as_ref().map_or_else(|| self.set.background_color.get(), |c| c.1);
        match background {
            Background::Texture => {
                for [down, from, height] in CONTAINER_STRIPS {
                    let rect = [x, y + f64::from(down) * scale, w, f64::from(height) * scale];
                    r.texture_part(CONTAINER, rect, [0.0, from as f32], [176, height], [256, 256], color);
                }
            },
            Background::Outline => outline(r, x, y, scale, color),
            Background::Flat => r.quad(x, y, w, h, color),
            Background::None => {}
        }
        r.post(move |r| {
            let inside = if background == Background::Texture { [8.0, 7.0] } else { [1.0, 1.0] };
            for index in 0..27 {
                let stack = if r.host.local_player().is_none() {
                    PREVIEW_ITEMS
                        .get(index)
                        .and_then(|id| crate::inv::key(r.host, id))
                        .and_then(|k| ItemStack::new(k, 64))
                } else if let Some((items, _)) = &container {
                    items.get(index).cloned().flatten()
                } else {
                    crate::inv::stack(r.host, index as i32 + 9)
                };
                let (row, i) = ((index / 9) as f64, (index % 9) as f64);
                let at = [x + (inside[0] + i * 18.0) * scale, y + (inside[1] + row * 18.0) * scale];
                r.item(stack.as_ref(), at[0] as i32, at[1] as i32, scale as f32, true, None);
            }
        });
    }
}

fn create(settings: &Settings, place: &Rc<Place>) -> Box<dyn Behaviour> {
    let calc = Late::default();
    let set = set(settings, &calc);
    let background = set.background.clone();
    super::sized(&calc, place, &set.custom_scale, &set.scale, move || size(background.get()));
    Box::new(Inventory { set, place: place.clone() })
}

pub fn info() -> Info {
    Info::new("inventory", "Displays your inventory.", create)
}
