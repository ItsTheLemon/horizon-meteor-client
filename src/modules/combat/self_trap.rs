//! `systems.modules.combat.SelfTrap`.
use super::surround::replaceable;
use crate::module::{Behaviour, Category, Info, Module};
use crate::player::{self, add};
use crate::renderer::{Color, Renderer3D, ShapeMode, rgba};
use crate::settings::{ListOf, Setting, Settings, boolean, color, int, list};
use crate::{inv, place};
use mod_api::{BlockKey, ClientHost};

crate::meteor_enum! {
    pub enum TopMode { AntiFacePlace => "AntiFacePlace", Full => "Full", Top => "Top", None => "None" }
}
crate::meteor_enum! {
    pub enum BottomMode { Single => "Single", None => "None" }
}

struct SelfTrap {
    blocks: Setting<Vec<String>>,
    top: Setting<TopMode>,
    bottom: Setting<BottomMode>,
    delay_setting: Setting<i32>,
    center: Setting<bool>,
    turn_off: Setting<bool>,
    rotate: Setting<bool>,
    render: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    side: Setting<Color>,
    line: Setting<Color>,
    positions: Vec<[i32; 3]>,
    placed: bool,
    delay: i32,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "self-trap", "Places blocks above your head."),
        SelfTrap::new,
    );
}

const FACE: [[i32; 3]; 4] = [[1, 1, 0], [-1, 1, 0], [0, 1, 1], [0, 1, -1]];

impl SelfTrap {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let r = settings.group("Render");
        SelfTrap {
            blocks: g.add(list(
                ListOf::Block,
                "whitelist",
                "Which blocks to use.",
                &["minecraft:obsidian", "minecraft:netherite_block"],
            )),
            top: g.add(TopMode::setting("top-mode", "Which positions to place on your top half.", TopMode::Top)),
            bottom: g.add(BottomMode::setting(
                "bottom-mode",
                "Which positions to place on your bottom half.",
                BottomMode::None,
            )),
            delay_setting: g.add(int("place-delay", "How many ticks between block placements.", 1)),
            center: g.add(boolean("center", "Centers you on the block you are standing on before placing.", true)),
            turn_off: g.add(boolean("turn-off", "Turns off after placing.", true)),
            rotate: g.add(boolean("rotate", "Sends rotation packets to the server when placing.", true)),
            render: r.add(boolean("render", "Renders a block overlay where the blocks will be placed.", true)),
            shape_mode: r.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both)),
            side: r.add(color(
                "side-color",
                "The color of the sides of the blocks being rendered.",
                rgba(204, 0, 0, 10),
            )),
            line: r.add(color(
                "line-color",
                "The color of the lines of the blocks being rendered.",
                rgba(204, 0, 0, 255),
            )),
            positions: Vec::new(),
            placed: false,
            delay: 0,
        }
    }

    fn find_place_pos(&mut self, host: &dyn ClientHost, block: Option<BlockKey>) {
        self.positions.clear();
        let pos = player::block_position(host);
        let mut offsets: Vec<[i32; 3]> = Vec::new();
        match self.top.get() {
            TopMode::Full => {
                offsets.push([0, 2, 0]);
                offsets.extend(FACE);
            }
            TopMode::Top => offsets.push([0, 2, 0]),
            TopMode::AntiFacePlace => offsets.extend(FACE),
            TopMode::None => {}
        }
        if self.bottom.get() == BottomMode::Single {
            offsets.push([0, -1, 0]);
        }
        for offset in offsets {
            let at = add(pos, offset);
            if !self.positions.contains(&at) && replaceable(host, at) && place::can_place_block(host, at, true, block) {
                self.positions.push(at);
            }
        }
    }
}

impl Behaviour for SelfTrap {
    fn on_activate(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.positions.clear();
        self.delay = 0;
        self.placed = false;
        if self.center.get() {
            player::center_player(host);
        }
    }

    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let mut off = false;
        for id in self.blocks.get() {
            let item = inv::find_item_in_hotbar(host, &[&id]);
            if self.turn_off.get() && ((self.placed && self.positions.is_empty()) || !item.found()) {
                // Java toggles once per listed block here, so a second one switches it on again
                off = !off;
                if off {
                    m.queue_toggle();
                } else {
                    m.toggle_queued.set(false);
                    self.on_activate(m, host);
                }
                continue;
            }
            if !item.found() {
                self.positions.clear();
                continue;
            }
            self.find_place_pos(host, host.block_key(&id));
            if self.delay >= self.delay_setting.get() && !self.positions.is_empty() {
                let at = self.positions[self.positions.len() - 1];
                if place::place_at(host, at, item, self.rotate.get().then_some(50), true, true, true) {
                    self.positions.pop();
                    self.placed = true;
                }
                self.delay = 0;
            } else {
                self.delay += 1;
            }
            return;
        }
    }

    fn render_3d(&mut self, _m: &Module, _host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        if !self.render.get() || self.positions.is_empty() {
            return;
        }
        let mut r = Renderer3D::default();
        for &pos in &self.positions {
            r.block(pos, self.side.get(), self.line.get(), self.shape_mode.get(), 0);
        }
        r.flush(&mut *event.draw);
    }
}
