//! `systems.modules.render.StorageESP`. Shader mode: `native/esp.rs` makes the blocks' models and
//! `native/outline.rs` draws them and their outline, as for ESP.
use super::esp::Outline;
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, ShapeMode, dir, rgba};
use crate::settings::{ListOf, Setting, Settings, boolean, color, double, int, list};
use crate::utils;
use mod_api::{ClientHost, HostBlockStates};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

crate::meteor_enum!(
    enum Mode { Box => "Box", Shader => "Shader" }
);

pub const STORAGE: &[&str] = &[
    "minecraft:barrel", "minecraft:blast_furnace", "minecraft:brewing_stand", "minecraft:campfire", "minecraft:chest",
    "minecraft:chiseled_bookshelf", "minecraft:crafter", "minecraft:dispenser", "minecraft:decorated_pot",
    "minecraft:dropper", "minecraft:ender_chest", "minecraft:furnace", "minecraft:hopper", "minecraft:shulker_box",
    "minecraft:smoker", "minecraft:trapped_chest",
];

thread_local! {
    /// Shader mode: the blocks last drawn, with their colour (red in the low byte).
    static MODELS: RefCell<(Vec<([i32; 3], u32)>, Outline)> = RefCell::default();
}

/// `renderShader`'s blocks, once each frame.
pub fn take_models() -> (Vec<([i32; 3], u32)>, Outline) {
    MODELS.take()
}

struct Found {
    pos: [i32; 3],
    id: String,
    /// `Dir` bit of the other half of a double chest.
    connected: i32,
}

struct StorageEsp {
    mode: Setting<Mode>,
    blocks: Setting<Vec<String>>,
    tracers: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    fill_opacity: Setting<i32>,
    chest: Setting<Color>,
    trapped_chest: Setting<Color>,
    barrel: Setting<Color>,
    shulker: Setting<Color>,
    ender_chest: Setting<Color>,
    other: Setting<Color>,
    width: Setting<i32>,
    glow_multiplier: Setting<f64>,
    fade_distance: Setting<f64>,
    hide_opened: Setting<bool>,
    opened_color: Setting<Color>,
    interacted: Rc<RefCell<HashSet<[i32; 3]>>>,
    used: Vec<[i32; 3]>,
    found: Vec<Found>,
    count: usize,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "storage-esp", "Renders all specified storage blocks."),
        StorageEsp::new,
    );
}

/// The other half of a double chest: the step to it and its `Dir` bit.
fn other_half(host: &dyn ClientHost, pos: [i32; 3]) -> Option<([i32; 3], i32)> {
    let level = host.client_session().client_level()?;
    let state = level.block_state(host, pos)?;
    let text = host.block_state_string(state)?;
    if !text.starts_with("minecraft:chest[") && !text.starts_with("minecraft:trapped_chest[") && !text.contains("copper_chest[") {
        return None;
    }
    let left = text.contains("type=left");
    if !left && !text.contains("type=right") {
        return None;
    }
    let facing = ["north", "east", "south", "west"].iter().position(|f| text.contains(&format!("facing={f}")))?;
    // clockwise from the facing for a left half, counter-clockwise for a right one
    let side = (facing + if left { 1 } else { 3 }) % 4;
    Some([
        ([0, 0, -1], dir::NORTH),
        ([1, 0, 0], dir::EAST),
        ([0, 0, 1], dir::SOUTH),
        ([-1, 0, 0], dir::WEST),
    ][side])
}

/// `Utils.blockEntities()`: those of every loaded chunk.
pub fn block_entities(host: &dyn ClientHost) -> Vec<([i32; 3], String)> {
    let Some(level) = host.client_session().client_level() else { return Vec::new() };
    let Some((min_y, height)) = level.height(host) else { return Vec::new() };
    // the query takes at most 64 chunks at a time
    let tiles: HashSet<[i32; 2]> = level
        .loaded_chunks(host)
        .unwrap_or_default()
        .into_iter()
        .map(|c| c.pos().map(|v| v.div_euclid(8)))
        .collect();
    let mut out = Vec::new();
    for [x, z] in tiles {
        let min = [x * 128, min_y, z * 128];
        let max = [min[0] + 128, min_y + height, min[2] + 128];
        out.extend(level.block_entities(host, min, max).unwrap_or_default().into_iter().map(|b| (b.pos, b.id)));
    }
    out
}

impl StorageEsp {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let o = settings.group("Opened Rendering");
        let mode = g.add(Mode::setting("mode", "Rendering mode.", Mode::Shader));
        let blocks = g.add(list(ListOf::BlockEntityType, "storage-blocks", "Select the storage blocks to display.", STORAGE));
        let tracers = g.add(boolean("tracers", "Draws tracers to storage blocks.", false));
        let shape_mode = g.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both));
        let s = shape_mode.clone();
        let fill_opacity = g.add(
            int("fill-opacity", "The opacity of the shape fill.", 50)
                .visible(move || s.get() != ShapeMode::Lines)
                .range(0, 255)
                .slider_max(255),
        );
        let m = mode.clone();
        let width = g.add(int("width", "The width of the shader outline.", 1).visible(move || m.get() == Mode::Shader).range(1, 10).slider(1, 5));
        let m = mode.clone();
        let glow_multiplier = g.add(
            double("glow-multiplier", "Multiplier for glow effect", 3.5)
                .visible(move || m.get() == Mode::Shader)
                .decimal_places(3)
                .min(0)
                .slider_max(10),
        );
        StorageEsp {
            mode, blocks, tracers, shape_mode, fill_opacity, width, glow_multiplier,
            chest: g.add(color("chest", "The color of chests.", rgba(255, 160, 0, 255))),
            trapped_chest: g.add(color("trapped-chest", "The color of trapped chests.", rgba(255, 0, 0, 255))),
            barrel: g.add(color("barrel", "The color of barrels.", rgba(255, 160, 0, 255))),
            shulker: g.add(color("shulker", "The color of Shulker Boxes.", rgba(255, 160, 0, 255))),
            ender_chest: g.add(color("ender-chest", "The color of Ender Chests.", rgba(120, 0, 255, 255))),
            other: g.add(color("other", "The color of furnaces, dispensers, droppers and hoppers.", rgba(140, 140, 140, 255))),
            fade_distance: g.add(double("fade-distance", "The distance at which the color will fade.", 6.0).min(0).slider_max(12)),
            hide_opened: o.add(boolean("hide-opened", "Hides opened containers.", false)),
            opened_color: o.add(color(
                "opened-color",
                "Optional setting to change colors of opened chests, as opposed to not rendering. Disabled at zero opacity.",
                rgba(203, 90, 203, 0),
            )),
            interacted: Default::default(),
            used: Vec::new(),
            found: Vec::new(),
            count: 0,
        }
    }

    /// `getBlockEntityColor`.
    fn color_of(&self, id: &str) -> Option<Color> {
        Some(match id.strip_prefix("minecraft:").unwrap_or(id) {
            "trapped_chest" => self.trapped_chest.get(),
            "chest" => self.chest.get(),
            "barrel" => self.barrel.get(),
            "shulker_box" => self.shulker.get(),
            "ender_chest" => self.ender_chest.get(),
            "furnace" | "blast_furnace" | "smoker" | "brewing_stand" | "chiseled_bookshelf" | "crafter" | "dispenser"
            | "dropper" | "decorated_pot" | "hopper" => self.other.get(),
            _ => return None,
        })
    }
}

impl Behaviour for StorageEsp {
    fn widget(&self) -> Option<crate::gui::widget::VList> {
        let interacted = self.interacted.clone();
        let mut list = crate::gui::widget::VList::default();
        crate::gui::widget::Container::add(
            &mut list,
            crate::gui::controls::button("Clear Rendering Cache", move |_, _| interacted.borrow_mut().clear()),
        )
        .expand_x();
        Some(list)
    }

    fn block_used(&mut self, _m: &Module, pos: [i32; 3]) {
        self.used.push(pos);
    }

    fn tick_post(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        let found = block_entities(host);
        for pos in std::mem::take(&mut self.used) {
            if !found.iter().any(|(p, _)| *p == pos) {
                continue;
            }
            self.interacted.borrow_mut().insert(pos);
            if let Some((step, _)) = other_half(host, pos) {
                self.interacted.borrow_mut().insert(std::array::from_fn(|i| pos[i] + step[i]));
            }
        }
        self.found = self.blocks.with(|wanted| {
            found
                .into_iter()
                .filter(|(_, id)| wanted.contains(id))
                .map(|(pos, id)| {
                    // `renderBox` asks for the chest and the trapped chest, not the copper ones
                    let block = || host.client_session().client_level()?.block_state(host, pos).and_then(|s| host.block_state_string(s));
                    let connected = other_half(host, pos)
                        .filter(|_| !block().is_some_and(|b| b.contains("copper_chest[")))
                        .map_or(0, |(_, bit)| bit);
                    Found { pos, id, connected }
                })
                .collect()
        });
    }

    fn render_3d(&mut self, _m: &Module, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        self.count = 0;
        let Some(player) = utils::player_entity(host).and_then(|me| me.position(host)) else { return };
        let center = utils::screen_center(host, event.view);
        let mut r = Renderer3D::default();
        let mut models = Vec::new();
        let interacted = self.interacted.borrow();
        for f in &self.found {
            let opened = interacted.contains(&f.pos);
            if opened && self.hide_opened.get() {
                continue;
            }
            let Some(mut line) = self.color_of(&f.id) else { continue };
            let mut side = line;
            side.a = self.fill_opacity.get();
            let over = self.opened_color.get();
            if opened && over.a > 0 {
                line = over;
                side = over;
                side.a = self.fill_opacity.get();
            }
            let p = f.pos.map(f64::from);
            let dist = utils::squared_distance(player, p.map(|c| c + 0.5));
            let fade = self.fade_distance.get() * self.fade_distance.get();
            let a = if dist <= fade { dist / fade } else { 1.0 };
            if a < 0.075 {
                continue;
            }
            line.a = (f64::from(line.a) * a) as i32;
            side.a = (f64::from(side.a) * a) as i32;
            if self.tracers.get() {
                r.line(center, p.map(|c| c + 0.5), line);
            }
            if self.mode.get() == Mode::Shader {
                models.push((f.pos, crate::renderer::argb(line).rotate_left(8).swap_bytes()));
            }
            if self.mode.get() == Mode::Box {
                let mut min = p;
                let mut max = p.map(|c| c + 1.0);
                let id = f.id.as_str();
                if matches!(id, "minecraft:chest" | "minecraft:trapped_chest" | "minecraft:ender_chest") {
                    let inset = 1.0 / 16.0;
                    if f.connected & dir::WEST == 0 {
                        min[0] += inset;
                    }
                    if f.connected & dir::NORTH == 0 {
                        min[2] += inset;
                    }
                    if f.connected & dir::EAST == 0 {
                        max[0] -= inset;
                    }
                    max[1] -= inset * 2.0;
                    if f.connected & dir::SOUTH == 0 {
                        max[2] -= inset;
                    }
                }
                r.boxed(min, max, side, line, self.shape_mode.get(), f.connected);
            }
            self.count += 1;
        }
        drop(interacted);
        if !models.is_empty() {
            let outline = Outline {
                points: Vec::new(),
                width: self.width.get(),
                fill_opacity: self.fill_opacity.get() as f32 / 255.0,
                shape_mode: self.shape_mode.get() as i32,
                glow_multiplier: self.glow_multiplier.get() as f32,
            };
            MODELS.set((models, outline));
        }
        r.flush(&mut *event.draw);
    }

    fn info_string(&self) -> Option<String> {
        Some(self.count.to_string())
    }
}
