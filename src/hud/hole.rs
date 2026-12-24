//! `systems.hud.elements.HoleHud`.
use super::renderer::HudRenderer;
use crate::renderer::Color;
use crate::settings::{ListOf, Setting, SettingColor, Settings, boolean, color, double, list};
use crate::systems::hud::{Behaviour, Info, Late, Place, in_editor};
use std::rc::Rc;

const BG_COLOR: Color = Color::rgba(255, 25, 25, 100);
const OL_COLOR: Color = Color::rgba(255, 25, 25, 255);

struct Set {
    safe: Setting<Vec<String>>,
    custom_scale: Setting<bool>,
    scale: Setting<f64>,
    background: Setting<bool>,
    background_color: Setting<SettingColor>,
}

fn set(settings: &Settings, calc: &Late) -> Set {
    let g_general = settings.default_group();
    let g_scale = settings.group("Scale");
    let g_background = settings.group("Background");
    let safe = g_general.add(list(ListOf::Block, "safe-blocks", "Which blocks to consider safe.", &["minecraft:obsidian", "minecraft:bedrock", "minecraft:crying_obsidian", "minecraft:netherite_block"]));
    let custom_scale = g_scale.add(boolean("custom-scale", "Applies a custom scale to this hud element.", false).on_changed({ let calc = calc.clone(); move |_| calc.call() }));
    let scale = g_scale.add(double("scale", "Custom scale.", 2.0).visible({ let custom_scale = custom_scale.clone(); move || custom_scale.get() }).min(0.5).slider(0.5, 3).on_changed({ let calc = calc.clone(); move |_| calc.call() }));
    let background = g_background.add(boolean("background", "Displays background.", false));
    let background_color = g_background.add(color("background-color", "Color used for the background.", SettingColor::rgba(25, 25, 25, 50)).visible({ let background = background.clone(); move || background.get() }));
    Set { safe, custom_scale, scale, background, background_color }
}

struct Hole {
    set: Set,
    place: Rc<Place>,
}

/// `Facing`: the turn from where the player looks, and its square of the three by three.
const FACINGS: [(f32, [f64; 2]); 4] =
    [(-90.0, [0.0, 16.0]), (0.0, [16.0, 0.0]), (90.0, [32.0, 16.0]), (180.0, [16.0, 32.0])];

impl Hole {
    fn scale(&self) -> f64 {
        if self.set.custom_scale.get() { self.set.scale.get() } else { *self.set.scale.default_value() }
    }
}

/// `Direction.fromYRot`: south, west, north, east.
fn step(yaw: f32) -> [i32; 3] {
    let i = ((yaw as f64 / 90.0 + 0.5).floor() as i32) & 3;
    [[0, 0, 1], [-1, 0, 0], [0, 0, -1], [1, 0, 0]][i as usize]
}

fn draw_block(r: &mut HudRenderer, turn: f32, [x, y]: [f64; 2], safe: &[String], scale: f64) {
    let mut at = None;
    let block = if in_editor() {
        "minecraft:obsidian".to_owned()
    } else {
        let yaw = r.host.local_rotation().unwrap_or_default()[0];
        let Some(p) = crate::utils::player_entity(r.host).and_then(|e| e.position(r.host)) else { return };
        let d = step(crate::interact::wrap_degrees(yaw + turn));
        let pos = [0, 1, 2].map(|i| p[i].floor() as i32 + d[i]);
        at = Some(pos);
        let Some(id) = crate::modules::world::vein_miner::block_id(r.host, pos) else { return };
        id
    };
    if !safe.contains(&block) {
        return;
    }
    r.item(super::display(r.host, &block).as_ref(), x as i32, y as i32, scale as f32, false, None);
    if let Some(stage) = at.and_then(super::destruction_at) {
        // drawn with the next thing that shows Meteor's own shapes, as in Java
        let percent = (stage as f32 / 9.0) as f64;
        r.quad(x, y, 16.0 * percent * scale, 16.0 * scale, BG_COLOR);
        r.quad(x, y, 16.0 * scale, scale, OL_COLOR);
        r.quad(x, y + 15.0 * scale, 16.0 * scale, scale, OL_COLOR);
        r.quad(x, y, scale, 16.0 * scale, OL_COLOR);
        r.quad(x + 15.0 * scale, y, scale, 16.0 * scale, OL_COLOR);
    }
}

impl Behaviour for Hole {
    fn render(&mut self, r: &mut HudRenderer) {
        let [x, y, w, h] = self.place.rect();
        let (safe, scale) = (self.set.safe.get(), self.scale() as f32 as f64);
        r.post(move |r| {
            for (turn, [dx, dy]) in FACINGS {
                draw_block(r, turn, [x + dx * scale, y + dy * scale], &safe, scale);
            }
        });
        if self.set.background.get() {
            r.quad(x, y, w, h, self.set.background_color.get());
        }
    }
}

fn create(settings: &Settings, place: &Rc<Place>) -> Box<dyn Behaviour> {
    let calc = Late::default();
    let set = set(settings, &calc);
    super::sized(&calc, place, &set.custom_scale, &set.scale, || [48.0, 48.0]);
    Box::new(Hole { set, place: place.clone() })
}

pub fn info() -> Info {
    Info::new("hole", "Displays information about the hole you are standing in.", create)
}
