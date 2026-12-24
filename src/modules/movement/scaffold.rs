//! `systems.modules.movement.Scaffold`.
use super::shared;
use crate::inv::{self, Found};
use crate::keys;
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{self, Me, Set as Put, look, moved};
use crate::renderer::{self, ShapeMode};
use crate::settings::{ListOf, Setting, SettingColor, Settings, boolean, color, double, int, list};
use crate::{place, utils};
use mod_api::{ClientHost, HostBlockStates, ItemStack};

crate::meteor_enum!(
    pub enum ListMode { Whitelist => "Whitelist", Blacklist => "Blacklist" }
);

#[derive(Clone)]
struct Set {
    blocks: Setting<Vec<String>>,
    blocks_filter: Setting<ListMode>,
    fast_tower: Setting<bool>,
    tower_speed: Setting<f64>,
    while_moving: Setting<bool>,
    only_on_click: Setting<bool>,
    render_swing: Setting<bool>,
    auto_switch: Setting<bool>,
    rotate: Setting<bool>,
    air_place: Setting<bool>,
    ahead_distance: Setting<f64>,
    place_range: Setting<f64>,
    radius: Setting<f64>,
    blocks_per_tick: Setting<i32>,
    render: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    side_color: Setting<SettingColor>,
    line_color: Setting<SettingColor>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let sg_render = settings.group("Render");
        let blocks = sg_general.add(list(ListOf::Block, "blocks", "Selected blocks.", &[]));
        let blocks_filter = sg_general.add(ListMode::setting("blocks-filter", "How to use the block list setting", ListMode::Blacklist));
        let fast_tower = sg_general.add(boolean("fast-tower", "Whether or not to scaffold upwards faster.", false));
        let tower_speed = sg_general.add(double("tower-speed", "The speed at which to tower.", 0.5).min(0).slider_max(1).visible({ let fast_tower = fast_tower.clone(); move || fast_tower.get() }));
        let while_moving = sg_general.add(boolean("while-moving", "Allows you to tower while moving.", false).visible({ let fast_tower = fast_tower.clone(); move || fast_tower.get() }));
        let only_on_click = sg_general.add(boolean("only-on-click", "Only places blocks when holding right click.", false));
        let render_swing = sg_general.add(boolean("swing", "Renders your client-side swing.", false));
        let auto_switch = sg_general.add(boolean("auto-switch", "Automatically swaps to a block before placing.", true));
        let rotate = sg_general.add(boolean("rotate", "Rotates towards the blocks being placed.", true));
        let air_place = sg_general.add(boolean("air-place", "Allow air place. This also allows you to modify scaffold radius.", false));
        let ahead_distance = sg_general.add(double("ahead-distance", "How far ahead to place blocks.", 0.0).min(0).slider_max(1).visible({ let air_place = air_place.clone(); move || !air_place.get() }));
        let place_range = sg_general.add(double("closest-block-range", "How far can scaffold place blocks when you are in air.", 4.0).min(0).slider_max(8).visible({ let air_place = air_place.clone(); move || !air_place.get() }));
        let radius = sg_general.add(double("radius", "Scaffold radius.", 0.0).min(0).max(6).visible({ let air_place = air_place.clone(); move || air_place.get() }));
        let blocks_per_tick = sg_general.add(int("blocks-per-tick", "How many blocks to place in one tick.", 3).min(1).visible({ let air_place = air_place.clone(); move || air_place.get() }));
        let render = sg_render.add(boolean("render", "Whether to render blocks that have been placed.", true));
        let shape_mode = sg_render.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both).visible({ let render = render.clone(); move || render.get() }));
        let side_color = sg_render.add(color("side-color", "The side color of the target block rendering.", renderer::rgba(197, 137, 232, 10)).visible({ let render = render.clone(); move || render.get() }));
        let line_color = sg_render.add(color("line-color", "The line color of the target block rendering.", renderer::rgba(197, 137, 232, 255)).visible({ let render = render.clone(); move || render.get() }));
        Set { blocks, blocks_filter, fast_tower, tower_speed, while_moving, only_on_click, render_swing, auto_switch, rotate, air_place, ahead_distance, place_range, radius, blocks_per_tick, render, shape_mode, side_color, line_color }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "scaffold", "Automatically places blocks under you."), Scaffold::new);
}

// ---- behaviour
shared!("scaffold");

const SIDES: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

struct Scaffold {
    s: Set,
    bp: [i32; 3],
}

/// `scaffolding()`.
pub fn scaffolding() -> bool {
    on().is_some_and(|s| !s.only_on_click.get() || motion::use_down())
}

/// `block instanceof FallingBlock` with a full default shape.
fn falling(id: &str) -> bool {
    matches!(id, "minecraft:sand" | "minecraft:red_sand" | "minecraft:gravel") || id.ends_with("_concrete_powder")
}

/// `getClosestPlaceSide(pos)`.
fn closest_place_side(me: Me, pos: [i32; 3]) -> Option<[i32; 3]> {
    let host = me.host();
    let eye = me.body().eye();
    let mut best: Option<([i32; 3], f64)> = None;
    for side in SIDES {
        let next: [i32; 3] = std::array::from_fn(|i| pos[i] + side[i]);
        let Some(state) = me.state(next) else { continue };
        if motion::is_air(&me.block(next)) || place::clickable(host, state) || host.state_fluid_state(state).is_some_and(|f| f.amount > 0) {
            continue;
        }
        let distance = utils::squared_distance(eye, next.map(f64::from));
        if best.is_none_or(|(_, d)| distance < d) {
            best = Some((side, distance));
        }
    }
    best.map(|(side, _)| side)
}

impl Scaffold {
    fn new(settings: &Settings) -> Self {
        let s = Set::new(settings);
        share(&s);
        Scaffold { s, bp: [0; 3] }
    }
    fn valid_item(&self, me: Me, stack: &ItemStack, pos: [i32; 3]) -> bool {
        let host = me.host();
        let Some(block) = host.item_block(stack.item()) else { return false };
        let id = block.id(host).to_string();
        // ListMode.allows
        if self.s.blocks.get().iter().any(|b| *b == id) != (self.s.blocks_filter.get() == ListMode::Whitelist) {
            return false;
        }
        // a shulker box without its block entity is a full block
        let full = id.ends_with("shulker_box")
            || host.block_state_default(block).is_some_and(|s| crate::interact::collision_boxes(host, s) == [[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]);
        if !full {
            return false;
        }
        if !falling(&id) {
            return true;
        }
        // FallingBlock.isFree
        let Some(state) = me.state(pos) else { return false };
        let at = me.block(pos);
        let free = motion::is_air(&at)
            || matches!(at.as_str(), "minecraft:fire" | "minecraft:soul_fire" | "minecraft:water" | "minecraft:lava")
            || host.block_states().replaceable(state).unwrap_or(false);
        !free
    }
    fn find(&self, me: Me, pos: [i32; 3]) -> Found {
        inv::find_in_hotbar(me.host(), &|s| s.is_some_and(|s| self.valid_item(me, s, pos)))
    }
    fn usable(&self, me: Me, item: Found) -> bool {
        item.found() && (self.s.auto_switch.get() || item.hand(me.host()).is_some())
    }
    fn towering(&self, me: Me) -> bool {
        scaffolding()
            && self.s.fast_tower.get()
            && keys::is_down(keys::JUMP)
            && !keys::is_down(keys::SHIFT)
            && (self.s.while_moving.get() || !me.body().is_moving())
            && self.usable(me, self.find(me, self.bp))
    }
    fn place(&self, host: &mut dyn ClientHost, me: Me, bp: [i32; 3]) -> bool {
        let item = self.find(me, bp);
        if !self.usable(me, item) {
            return false;
        }
        if !place::place_at(host, bp, item, self.s.rotate.get().then_some(50), self.s.render_swing.get(), true, true) {
            return false;
        }
        // Render block if was placed
        if self.s.render.get() {
            renderer::render_ticking_block(bp, self.s.side_color.get().into(), self.s.line_color.get().into(), self.s.shape_mode.get(), 8);
        }
        true
    }
    /// The block near the player that something can hold, closest to `target`.
    fn closest(&mut self, me: Me, target: [i32; 3]) -> Option<[i32; 3]> {
        let host = me.host();
        let p = me.body();
        let range = self.s.place_range.get();
        let ends = |c: f64| ((c - range) as i32, c + range);
        let ((x0, x1), (z0, z1)) = (ends(p.pos[0]), ends(p.pos[2]));
        let y0 = f64::from(me.min_y()).max(p.pos[1] - range) as i32;
        let height = host.client_session().client_level().and_then(|l| l.height(host)).map_or(384, |(_, h)| h);
        let y1 = f64::from(height).min(p.pos[1] + range);
        let mut best: Option<([i32; 3], i64)> = None;
        let below = |from: i32, to: f64| (from..).take_while(move |c| f64::from(*c) < to);
        for x in below(x0, x1) {
            for z in below(z0, z1) {
                for y in below(y0, y1) {
                    let bp = [x, y, z];
                    // the search moves the module's own position, and leaves it at its last block
                    self.bp = bp;
                    if place::place_side(host, bp).is_none() || !place::can_place(host, bp, true) {
                        continue;
                    }
                    let Some(side) = closest_place_side(me, bp) else { continue };
                    let held: [f64; 3] = std::array::from_fn(|i| f64::from(bp[i] + side[i]) + 0.5);
                    if utils::squared_distance(p.eye(), held) > 36.0 {
                        continue;
                    }
                    let far: i64 = (0..3).map(|i| i64::from(bp[i] - target[i]).pow(2)).sum();
                    if best.is_none_or(|(_, d)| far < d) {
                        best = Some((bp, far));
                    }
                }
            }
        }
        best.map(|(bp, _)| bp)
    }
}

impl Behaviour for Scaffold {
    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let Some(me) = motion::me() else { return };
        if self.s.only_on_click.get() && !motion::use_down() {
            return;
        }
        let p = me.body();
        let feet = p.block_pos();
        let vec: [f64; 3] = std::array::from_fn(|i| p.pos[i] + p.velocity[i] + if i == 1 { -0.75 } else { 0.0 });
        let floor = |v: [f64; 3]| v.map(|c| c.floor() as i32);
        let air_place = self.s.air_place.get();
        let shift = keys::is_down(keys::SHIFT);
        if air_place {
            self.bp = floor(vec);
        } else {
            let mut pos = p.pos;
            let ahead = self.s.ahead_distance.get();
            if ahead != 0.0 && !self.towering(me) && !me.collision([feet[0], feet[1] - 1, feet[2]]).is_empty() {
                let [x, _, z] = look(p.yaw, 0.0).map(|c| c * ahead);
                for (key, dx, dz) in [(keys::UP, x, z), (keys::DOWN, -x, -z), (keys::LEFT, z, -x), (keys::RIGHT, -z, x)] {
                    if keys::is_down(key) {
                        pos[0] += dx;
                        pos[2] += dz;
                    }
                }
            }
            self.bp = floor([pos[0], vec[1], pos[2]]);
        }
        if shift && !keys::is_down(keys::JUMP) && p.pos[1] + vec[1] > -1.0 {
            self.bp[1] -= 1;
        }
        if self.bp[1] >= feet[1] {
            self.bp[1] = feet[1] - 1;
        }
        if !air_place && place::place_side(host, self.bp).is_none() {
            let target = self.bp;
            match self.closest(me, target) {
                Some(bp) => self.bp = bp,
                None => return,
            }
        }

        if air_place {
            let bp = self.bp;
            let radius = self.s.radius.get();
            let along = |c: i32| {
                let (from, to) = ((f64::from(c) - radius) as i32, f64::from(c) + radius);
                (from..).take_while(move |v| f64::from(*v) <= to)
            };
            let mut blocks = Vec::new();
            for x in along(bp[0]) {
                for z in along(bp[2]) {
                    let at = [x, bp[1], z];
                    let near = utils::squared_distance(p.pos, crate::player::center(at)).sqrt() <= radius;
                    if near || (x == bp[0] && z == bp[2]) {
                        blocks.push(at);
                    }
                }
            }
            let far = |b: &[i32; 3]| utils::squared_distance(p.pos, b.map(f64::from));
            blocks.sort_by(|a, b| far(a).total_cmp(&far(b)));
            let mut counter = 0;
            for block in blocks {
                if self.place(host, me, block) {
                    counter += 1;
                }
                if counter >= self.s.blocks_per_tick.get() {
                    break;
                }
            }
        } else {
            self.place(host, me, self.bp);
        }

        if self.s.fast_tower.get() && keys::is_down(keys::JUMP) && !shift && self.usable(me, self.find(me, self.bp)) {
            let p = me.body();
            if !me.hits_blocks(moved(p.bounds(), [0.0, 1.0, 0.0])) {
                // If there is no block above the player: move the player up, so he can place another block
                if self.s.while_moving.get() || !p.is_moving() {
                    me.set_velocity_y(self.s.tower_speed.get());
                }
            } else {
                // If there is a block above the player: move the player down, so he's on top of the placed block
                me.set_velocity_y(p.pos[1].ceil() - p.pos[1]);
                me.set(Put::OnGround(true));
            }
        }
    }
}
