//! `systems.modules.combat.AutoTrap`.
use super::NextRender;
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{ShapeMode, rgba};
use crate::settings::{SettingGroup, color, ListOf, Setting, Settings, boolean, double, int, list};
use crate::utils::{self, SortPriority};
use crate::{place, player};
use mod_api::{ClientHost, EntityRef};

crate::meteor_enum! {
    pub enum TopMode { Full => "Full", Top => "Top", Face => "Face", None => "None" }
}
crate::meteor_enum! {
    pub enum BottomMode { Single => "Single", Platform => "Platform", Full => "Full", None => "None" }
}

struct AutoTrap {
    blocks: Setting<Vec<String>>,
    place_range: Setting<f64>,
    walls_range: Setting<f64>,
    priority: Setting<SortPriority>,
    target_range: Setting<f64>,
    delay: Setting<i32>,
    blocks_per_tick: Setting<i32>,
    top: Setting<TopMode>,
    bottom: Setting<BottomMode>,
    self_toggle: Setting<bool>,
    rotate: Setting<bool>,
    look: NextRender,
    positions: Vec<[i32; 3]>,
    target: Option<EntityRef>,
    name: Option<String>,
    placed: bool,
    timer: i32,
}

fn next_render(g: &SettingGroup) -> NextRender {
    let render = g.add(boolean("render", "Renders an overlay where blocks will be placed.", true));
    let on = render.clone();
    let shape_mode = g.add(
        ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both).visible(move || on.get()),
    );
    let add = |name, description, default, sides: bool| {
        let (on, mode) = (render.clone(), shape_mode.clone());
        g.add(color(name, description, default).visible(move || {
            on.get() && if sides { mode.get().sides() } else { mode.get().lines() }
        }))
    };
    NextRender {
        side: add("side-color", "The side color of the target block rendering.", rgba(197, 137, 232, 10), true),
        line: add("line-color", "The line color of the target block rendering.", rgba(197, 137, 232, 255), false),
        next_side: add(
            "next-side-color",
            "The side color of the next block to be placed.",
            rgba(227, 196, 245, 10),
            true,
        ),
        next_line: add("next-line-color", "The line color of the next block to be placed.", rgba(5, 139, 221, 255), false),
        render,
        shape_mode,
    }
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "auto-trap", "Traps people in a box to prevent them from moving."),
        AutoTrap::new,
    );
}

const FACE: [[i32; 3]; 4] = [[1, 1, 0], [-1, 1, 0], [0, 1, 1], [0, 1, -1]];

impl AutoTrap {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let r = settings.group("Render");
        AutoTrap {
            blocks: g.add(list(
                ListOf::Block,
                "whitelist",
                "Which blocks to use.",
                &["minecraft:obsidian", "minecraft:crying_obsidian"],
            )),
            place_range: g
                .add(double("place-range", "The range at which blocks can be placed.", 4.0).min(0).slider_max(6)),
            walls_range: g
                .add(double("walls-range", "Range in which to place when behind blocks.", 4.0).min(0).slider_max(6)),
            priority: g.add(SortPriority::setting(
                "target-priority",
                "How to select the player to target.",
                SortPriority::LowestHealth,
            )),
            target_range: g
                .add(double("target-range", "The maximum distance to target players.", 3.0).min(0).slider_max(10)),
            delay: g.add(int("place-delay", "How many ticks between block placements.", 1)),
            blocks_per_tick: g.add(int("blocks-per-tick", "How many blocks to place in one tick.", 1).min(1)),
            top: g.add(TopMode::setting(
                "top-blocks",
                "Which blocks to place on the top half of the target.",
                TopMode::Full,
            )),
            bottom: g.add(BottomMode::setting(
                "bottom-blocks",
                "Which blocks to place on the bottom half of the target.",
                BottomMode::Platform,
            )),
            self_toggle: g.add(boolean("self-toggle", "Turns off after placing all blocks.", true)),
            rotate: g.add(boolean("rotate", "Rotates towards blocks when placing.", true)),
            look: next_render(&r),
            positions: Vec::new(),
            target: None,
            name: None,
            placed: false,
            timer: 0,
        }
    }

    fn fill_place_array(&mut self, host: &dyn ClientHost, target: EntityRef) {
        self.positions.clear();
        let Some([min, max]) = target.bounding_box(host) else { return };
        let epsilon = 1e-5;
        let mut overlapped: Vec<[i32; 3]> = Vec::new();
        for (x, z) in [
            (min[0], min[2]),
            (min[0], max[2] - epsilon),
            (max[0] - epsilon, min[2]),
            (max[0] - epsilon, max[2] - epsilon),
        ] {
            let pos = [x, min[1], z].map(|c| c.floor() as i32);
            if !overlapped.contains(&pos) {
                overlapped.push(pos);
            }
        }
        for pos in overlapped {
            let top: &[[i32; 3]] = match self.top.get() {
                TopMode::Full => &[[0, 2, 0], FACE[0], FACE[1], FACE[2], FACE[3]],
                TopMode::Face => &FACE,
                TopMode::Top => &[[0, 2, 0]],
                TopMode::None => &[],
            };
            let bottom: &[[i32; 3]] = match self.bottom.get() {
                BottomMode::Platform => &[[0, -1, 0], [1, -1, 0], [-1, -1, 0], [0, -1, 1], [0, -1, -1]],
                BottomMode::Full => &[[0, -1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, -1], [0, 0, 1]],
                BottomMode::Single => &[[0, -1, 0]],
                BottomMode::None => &[],
            };
            for &offset in top.iter().chain(bottom) {
                let at = player::add(pos, offset);
                if !self.positions.contains(&at)
                    && place::can_place(host, at, true)
                    && !super::out_of_range(
                        host,
                        at,
                        player::center(at),
                        self.place_range.get(),
                        self.walls_range.get(),
                    )
                {
                    self.positions.push(at);
                }
            }
        }
        // the furthest first
        let me = player::position(host);
        self.positions.sort_by(|&a, &b| {
            let d = |p| utils::squared_distance(me, player::center(p));
            d(b).total_cmp(&d(a))
        });
    }
}

impl Behaviour for AutoTrap {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.target = None;
        self.name = None;
        self.positions.clear();
        self.timer = 0;
        self.placed = false;
    }

    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.positions.clear();
    }

    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if self.self_toggle.get() && self.placed && self.positions.is_empty() {
            self.placed = false;
            m.queue_toggle();
            return;
        }
        let block = super::find_block(host, &self.blocks);
        if !block.found() {
            return;
        }
        let range = self.target_range.get();
        if player::is_bad_target(host, self.target, range) {
            self.target = player::player_target(host, range, self.priority.get());
            self.name = self.target.map(|t| utils::entity_name(host, t));
            if player::is_bad_target(host, self.target, range) {
                return;
            }
        }
        let Some(target) = self.target else { return };
        self.fill_place_array(host, target);
        if self.timer >= self.delay.get() && !self.positions.is_empty() {
            let mut count = 0;
            for &pos in &self.positions {
                if count >= self.blocks_per_tick.get() {
                    break;
                }
                if place::place_at(host, pos, block, self.rotate.get().then_some(50), true, true, true) {
                    self.placed = true;
                    count += 1;
                }
            }
            self.timer = 0;
        } else {
            self.timer += 1;
        }
    }

    fn render_3d(&mut self, _m: &Module, _host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let blocks = self.positions.iter().map(|&p| (p, 0));
        self.look.draw(blocks, self.blocks_per_tick.get(), &mut *event.draw);
    }

    fn info_string(&self) -> Option<String> {
        self.name.clone()
    }
}
