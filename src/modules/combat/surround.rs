//! `systems.modules.combat.Surround`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::player::{HORIZONTAL, add};
use crate::renderer::{Color, Renderer3D, ShapeMode, dir, rgba};
use crate::settings::{ListOf, Setting, Settings, boolean, color, int, list};
use crate::{damage, game, interact, inv, place, player, rotations, utils};
use mod_api::{ClientHost, HostBlockStates};
use std::rc::Rc;

crate::meteor_enum! {
    pub enum Center { Never => "Never", OnActivate => "OnActivate", Incomplete => "Incomplete", Always => "Always" }
}

#[derive(Clone, Copy)]
enum BlockType {
    Safe,
    Normal,
    Unsafe,
}

struct Surround {
    blocks: Setting<Vec<String>>,
    delay: Setting<i32>,
    blocks_per_tick: Setting<i32>,
    center: Setting<Center>,
    double_height: Setting<bool>,
    only_on_ground: Setting<bool>,
    air_place: Setting<bool>,
    toggle_modules: Setting<bool>,
    toggle_back: Setting<bool>,
    modules: Setting<Vec<String>>,
    rotate: Setting<bool>,
    protect: Setting<bool>,
    toggle_on_y_change: Setting<bool>,
    toggle_on_complete: Setting<bool>,
    toggle_on_death: Setting<bool>,
    swing: Setting<bool>,
    render: Setting<bool>,
    render_below: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    /// Side and line, for safe, normal and unsafe blocks.
    colors: [[Setting<Color>; 2]; 3],
    to_activate: Vec<Rc<Module>>,
    timer: i32,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "surround", "Surrounds you in blocks to prevent massive crystal damage."),
        Surround::new,
    );
}

/// `blockFilter`.
fn block_filter(host: &dyn ClientHost, id: &str) -> bool {
    let Some(state) = host.block_key(id).and_then(|b| host.block_state_default(b)) else { return false };
    host.block_states().explosion_resistance(state).unwrap_or(0.0) >= 600.0
        && host.block_states().destroy_speed(state).unwrap_or(0.0) >= 0.0
        && id != "minecraft:reinforced_deepslate"
}

pub fn replaceable(host: &dyn ClientHost, pos: [i32; 3]) -> bool {
    let state = host.client_session().client_level().and_then(|l| l.block_state(host, pos));
    state.and_then(|s| host.block_states().replaceable(s)).unwrap_or(false)
}

impl Surround {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let t = settings.group("Toggles");
        let r = settings.group("Render");
        let blocks = g.add(
            list(
                ListOf::Block,
                "blocks",
                "What blocks to use for surround.",
                &["minecraft:obsidian", "minecraft:crying_obsidian", "minecraft:netherite_block"],
            )
            .filter(block_filter),
        );
        let delay = g.add(int("delay", "Delay, in ticks, between block placements.", 0).min(0));
        let blocks_per_tick = g.add(int("blocks-per-tick", "How many blocks to place in one tick.", 1).min(1));
        let center = g.add(Center::setting("center", "Teleports you to the center of the block.", Center::Incomplete));
        let double_height = g.add(boolean(
            "double-height",
            "Places obsidian on top of the original surround blocks to prevent people from face-placing you.",
            false,
        ));
        let only_on_ground =
            g.add(boolean("only-on-ground", "Works only when you are standing on blocks.", true));
        let air_place = g.add(boolean("air-place", "Allows Surround to place blocks in the air.", true));
        let toggle_modules =
            g.add(boolean("toggle-modules", "Turn off other modules when surround is activated.", false));
        let on = toggle_modules.clone();
        let toggle_back = g.add(
            boolean("toggle-back-on", "Turn the other modules back on when surround is deactivated.", false)
                .visible(move || on.get()),
        );
        let on = toggle_modules.clone();
        let modules = g.add(
            list(ListOf::Module, "modules", "Which modules to disable on activation.", &[]).visible(move || on.get()),
        );
        let rotate = g.add(boolean("rotate", "Automatically faces towards the obsidian being placed.", true));
        let protect = g.add(boolean(
            "protect",
            "Attempts to break crystals around surround positions to prevent surround break.",
            true,
        ));
        let toggle_on_y_change = t.add(boolean(
            "toggle-on-y-change",
            "Automatically disables when your y level changes (step, jumping, etc).",
            true,
        ));
        let toggle_on_complete =
            t.add(boolean("toggle-on-complete", "Toggles off when all blocks are placed.", false));
        let toggle_on_death = t.add(boolean("toggle-on-death", "Toggles off when you die.", true));
        let swing = r.add(boolean("swing", "Render your hand swinging when placing surround blocks.", true));
        let render = r.add(boolean("render", "Renders a block overlay where the obsidian will be placed.", true));
        let render_below = r.add(boolean("below", "Renders the block below you.", false));
        let shape_mode = r.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both));
        let mut add_color = |name, description, default: Color, sides: bool| {
            let (on, mode) = (render.clone(), shape_mode.clone());
            r.add(color(name, description, default).visible(move || {
                on.get() && if sides { mode.get().sides() } else { mode.get().lines() }
            }))
        };
        let colors = [
            [
                add_color("safe-side-color", "The side color for safe blocks.", rgba(13, 255, 0, 0), true),
                add_color("safe-line-color", "The line color for safe blocks.", rgba(13, 255, 0, 0), false),
            ],
            [
                add_color("normal-side-color", "The side color for normal blocks.", rgba(0, 255, 238, 12), true),
                add_color("normal-line-color", "The line color for normal blocks.", rgba(0, 255, 238, 100), false),
            ],
            [
                add_color("unsafe-side-color", "The side color for unsafe blocks.", rgba(204, 0, 0, 12), true),
                add_color("unsafe-line-color", "The line color for unsafe blocks.", rgba(204, 0, 0, 100), false),
            ],
        ];
        Surround {
            blocks,
            delay,
            blocks_per_tick,
            center,
            double_height,
            only_on_ground,
            air_place,
            toggle_modules,
            toggle_back,
            modules,
            rotate,
            protect,
            toggle_on_y_change,
            toggle_on_complete,
            toggle_on_death,
            swing,
            render,
            render_below,
            shape_mode,
            colors,
            to_activate: Vec::new(),
            timer: 0,
        }
    }

    fn draw(&self, host: &dyn ClientHost, r: &mut Renderer3D, pos: [i32; 3], exclude: i32) {
        let [side, line] = &self.colors[block_type(host, pos) as usize];
        r.block(pos, side.get(), line.get(), self.shape_mode.get(), exclude);
    }

    fn place(&self, host: &mut dyn ClientHost, pos: [i32; 3], block: inv::Found) -> bool {
        let rotate = self.rotate.get();
        let placed = place::place_at(host, pos, block, rotate.then_some(100), self.swing.get(), true, true);
        let threat = replaceable(host, pos) || game::is_being_mined(pos);
        if self.protect.get() && !placed && threat {
            let Some(me) = utils::me(host) else { return placed };
            let (lo, hi) = (pos.map(|c| f64::from(c - 1)), pos.map(|c| f64::from(c + 1)));
            let crystals: Vec<_> = utils::entities(host)
                .into_iter()
                .filter(|&e| {
                    utils::kind(host, e) == "minecraft:end_crystal"
                        && e.bounding_box(host).is_some_and(|[a, b]| (0..3).all(|i| a[i] < hi[i] && b[i] > lo[i]))
                        && e.position(host).is_some_and(|at| damage::crystal(host, me, at) < player::total_health(host))
                })
                .collect();
            for crystal in crystals {
                let id = crystal.id();
                if rotate {
                    // Java hands the pitch and the yaw over the wrong way round here
                    let (yaw, pitch) = interact::angles_to_entity(host, crystal).unwrap_or_default();
                    rotations::rotate_then(pitch, yaw, 0, move |host| game::send_attack_packet(host, id));
                } else {
                    game::send_attack_packet(host, id);
                }
                game::send_punch();
            }
        }
        placed
    }
}

fn block_type(host: &dyn ClientHost, pos: [i32; 3]) -> BlockType {
    let state = host.client_session().client_level().and_then(|l| l.block_state(host, pos));
    let Some(state) = state else { return BlockType::Unsafe };
    if host.block_states().destroy_speed(state).unwrap_or(0.0) < 0.0 {
        BlockType::Safe
    } else if host.block_states().explosion_resistance(state).unwrap_or(0.0) >= 600.0 {
        BlockType::Normal
    } else {
        BlockType::Unsafe
    }
}

fn is_air_place(host: &dyn ClientHost, pos: [i32; 3]) -> bool {
    player::DIRECTIONS.iter().all(|&d| replaceable(host, add(pos, d)))
}

impl Behaviour for Surround {
    fn on_activate(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if self.center.get() == Center::OnActivate {
            player::center_player(host);
        }
        self.timer = self.delay.get();
        if self.toggle_modules.get() {
            for name in self.modules.get() {
                let Some(module) = crate::modules::get(&name).filter(|x| x.is_active()) else { continue };
                if module.info.name == m.info.name {
                    m.queue_toggle();
                } else {
                    crate::modules::toggle(&module, host);
                }
                self.to_activate.push(module);
            }
        }
    }

    fn on_deactivate(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if self.toggle_back.get() && host.local_player().is_some() {
            for module in &self.to_activate {
                if module.info.name != m.info.name && !module.is_active() {
                    crate::modules::toggle(module, host);
                }
            }
        }
    }

    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        self.timer += 1;
        if self.timer - 1 < self.delay.get() {
            return;
        }
        if self.toggle_on_y_change.get() {
            let me = utils::me(host);
            let before = me.and_then(|e| e.previous_position(host)).map(|p| p[1]);
            if before.is_some_and(|y| y != player::position(host)[1]) {
                m.queue_toggle();
                return;
            }
        }
        if self.only_on_ground.get() && !player::on_ground(host) {
            return;
        }
        let block = super::find_block(host, &self.blocks);
        if !block.found() {
            return;
        }
        if self.center.get() == Center::Always {
            player::center_player(host);
        }
        let limit = self.blocks_per_tick.get();
        let (mut placed, mut complete) = (0, true);
        let pos = player::block_position(host);
        for direction in HORIZONTAL {
            let at = add(pos, direction);
            if !self.air_place.get() && is_air_place(host, at) && replaceable(host, at) {
                let below = add(at, [0, -1, 0]);
                if self.place(host, below, block) {
                    placed += 1;
                    if placed >= limit {
                        break;
                    }
                }
                if replaceable(host, below) {
                    complete = false;
                }
            }
            if self.place(host, at, block) {
                placed += 1;
                if placed >= limit {
                    break;
                }
            }
            if replaceable(host, at) {
                complete = false;
            }
        }
        if self.double_height.get() && complete {
            for direction in HORIZONTAL {
                let at = add(add(pos, direction), [0, 1, 0]);
                if self.place(host, at, block) {
                    placed += 1;
                    if placed >= limit {
                        break;
                    }
                }
                if replaceable(host, at) {
                    complete = false;
                }
            }
        }
        self.timer = 0;
        if complete && self.toggle_on_complete.get() {
            m.queue_toggle();
            return;
        }
        if !complete && self.center.get() == Center::Incomplete {
            player::center_player(host);
        }
    }

    fn player_killed(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if self.toggle_on_death.get() {
            m.queue_toggle();
            m.info(host, "Toggled off because you died.");
        }
    }

    fn render_3d(&mut self, _m: &Module, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        if !self.render.get() {
            return;
        }
        let mut r = Renderer3D::default();
        let pos = player::block_position(host);
        if self.render_below.get() {
            self.draw(host, &mut r, add(pos, [0, -1, 0]), 0);
        }
        let double = self.double_height.get();
        for direction in HORIZONTAL {
            let at = add(pos, direction);
            self.draw(host, &mut r, at, if double { dir::UP } else { 0 });
            if double {
                self.draw(host, &mut r, add(at, [0, 1, 0]), dir::DOWN);
            }
        }
        r.flush(&mut *event.draw);
    }
}
