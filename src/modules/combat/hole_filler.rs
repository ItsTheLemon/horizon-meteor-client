//! `systems.modules.combat.HoleFiller`.
use super::NextRender;
use super::surround::replaceable;
use crate::module::{Behaviour, Category, Info, Module};
use crate::player::{DIRECTIONS, HORIZONTAL, add, blast_resistant};
use crate::renderer::{ShapeMode, dir, rgba};
use crate::settings::{SettingGroup, color, Keybind, ListOf, Setting, Settings, boolean, double, int, keybind, list};
use crate::{inv, place, player, utils};
use mod_api::{ClientHost, EntityRef, GameMode};

/// `BlockIterator`'s own handler, `EventPriority.LOWEST - 1`.
pub const BLOCK_ITERATOR: i32 = -201;

struct HoleFiller {
    blocks: Setting<Vec<String>>,
    search_radius: Setting<i32>,
    place_range: Setting<f64>,
    walls_range: Setting<f64>,
    doubles: Setting<bool>,
    rotate: Setting<bool>,
    place_delay: Setting<i32>,
    blocks_per_tick: Setting<i32>,
    smart: Setting<bool>,
    force_fill: Setting<Keybind>,
    predict: Setting<bool>,
    ticks: Setting<f64>,
    ignore_safe: Setting<bool>,
    only_moving: Setting<bool>,
    target_range: Setting<f64>,
    feet_range: Setting<f64>,
    swing: Setting<bool>,
    look: NextRender,
    targets: Vec<EntityRef>,
    /// The hole and the face its box leaves out.
    holes: Vec<([i32; 3], i32)>,
    timer: i32,
    /// The blocks found this tick, for the block iterator's turn.
    registered: Option<inv::Found>,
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
        Info::new(Category::Combat, "hole-filler", "Fills holes with specified blocks."),
        HoleFiller::new,
    );
}

/// `Dir.get(direction)`.
fn face(d: [i32; 3]) -> i32 {
    match d {
        [0, 1, 0] => dir::UP,
        [0, -1, 0] => dir::DOWN,
        [0, 0, -1] => dir::NORTH,
        [0, 0, 1] => dir::SOUTH,
        [-1, 0, 0] => dir::WEST,
        _ => dir::EAST,
    }
}

impl HoleFiller {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let s = settings.group("Smart");
        let r = settings.group("Render");
        let blocks = g.add(list(
            ListOf::Block,
            "blocks",
            "Which blocks can be used to fill holes.",
            &[
                "minecraft:obsidian",
                "minecraft:crying_obsidian",
                "minecraft:netherite_block",
                "minecraft:respawn_anchor",
                "minecraft:cobweb",
            ],
        ));
        let search_radius =
            g.add(int("search-radius", "Horizontal radius in which to search for holes.", 5).min(0).slider_max(6));
        let place_range = g.add(
            double("place-range", "How far away from the player you can place a block.", 4.5).min(0).slider_max(6),
        );
        let walls_range = g.add(
            double("walls-range", "How far away from the player you can place a block behind walls.", 4.5)
                .min(0)
                .slider_max(6),
        );
        let doubles = g.add(boolean("doubles", "Fills double holes.", true));
        let rotate = g.add(boolean("rotate", "Automatically rotates towards the holes being filled.", false));
        let place_delay = g.add(int("place-delay", "The ticks delay between placement.", 1).min(0));
        let blocks_per_tick = g.add(int("blocks-per-tick", "How many blocks to place in one tick.", 3).min(1));
        let smart = s.add(boolean("smart", "Take more factors into account before filling a hole.", true));
        let on = |x: &Setting<bool>| {
            let x = x.clone();
            move || x.get()
        };
        let force_fill = s.add(
            keybind("force-fill", "Fills all holes around you regardless of target checks.", Keybind::none())
                .visible(on(&smart)),
        );
        let predict = s.add(
            boolean("predict-movement", "Predict target movement to account for ping.", true).visible(on(&smart)),
        );
        let (a, b) = (on(&smart), on(&predict));
        let ticks = s.add(
            double("ticks-to-predict", "How many ticks ahead we should predict for.", 10.0)
                .min(1)
                .slider_max(30)
                .visible(move || a() && b()),
        );
        let ignore_safe = s.add(boolean("ignore-safe", "Ignore players in safe holes.", true).visible(on(&smart)));
        let only_moving =
            s.add(boolean("only-moving", "Ignore players if they're standing still.", true).visible(on(&smart)));
        let target_range = s.add(
            double("target-range", "How far away to target players.", 7.0)
                .min(0)
                .slider(1, 10)
                .visible(on(&smart)),
        );
        let feet_range = s.add(
            double("feet-range", "How far from a hole a player's feet must be to fill it.", 1.5)
                .min(0)
                .slider_max(4)
                .visible(on(&smart)),
        );
        let swing = r.add(boolean("swing", "Swing the player's hand when placing.", true));
        HoleFiller {
            blocks,
            search_radius,
            place_range,
            walls_range,
            doubles,
            rotate,
            place_delay,
            blocks_per_tick,
            smart,
            force_fill,
            predict,
            ticks,
            ignore_safe,
            only_moving,
            target_range,
            feet_range,
            swing,
            look: next_render(&r),
            targets: Vec::new(),
            holes: Vec::new(),
            timer: 0,
            registered: None,
        }
    }

    fn valid_hole(&self, host: &dyn ClientHost, pos: [i32; 3]) -> bool {
        if !place::can_place(host, pos, true) || !replaceable(host, add(pos, [0, 1, 0])) {
            return false;
        }
        // the top of the block, since holes are seen from above
        let [x, y, z] = pos.map(f64::from);
        let at = [x + 0.5, y + 0.999, z + 0.5];
        if super::out_of_range(host, pos, at, self.place_range.get(), self.walls_range.get()) {
            return false;
        }
        if !self.smart.get() || self.force_fill.with(Keybind::is_pressed) {
            return true;
        }
        self.targets.iter().any(|&t| {
            t.position(host).is_some_and(|p| p[1] > f64::from(pos[1])) && self.is_close(host, t, pos)
        })
    }

    fn is_close(&self, host: &dyn ClientHost, target: EntityRef, pos: [i32; 3]) -> bool {
        let at = super::auto_web::predicted(host, target, self.predict.get().then(|| self.ticks.get()));
        let [x, y, z] = pos.map(f64::from);
        utils::squared_distance(at, [x + 0.5, y + 1.0, z + 0.5]).sqrt() < self.feet_range.get()
    }

    fn set_targets(&mut self, host: &dyn ClientHost) {
        let me = utils::me(host);
        let range = self.target_range.get();
        self.targets = utils::entities(host)
            .into_iter()
            .filter(|&e| {
                utils::is_player(host, e)
                    && Some(e) != me
                    && utils::squared_distance_to(host, e) <= range * range
                    && utils::game_mode(host, e) != Some(GameMode::Creative)
                    && !player::is_dead(host, e)
                    && !utils::is_friend(host, e)
                    && !(self.ignore_safe.get() && is_surrounded(host, e))
                    // as written in Java: the ones that move are left out
                    && !(self.only_moving.get() && e.position(host) != e.previous_position(host))
            })
            .collect();
    }

    fn probe(&self, host: &dyn ClientHost, pos: [i32; 3], holes: &mut Vec<([i32; 3], i32)>) {
        if !self.valid_hole(host, pos) {
            return;
        }
        let (mut surround, mut air) = (0, None);
        for d in DIRECTIONS {
            if d == [0, 1, 0] {
                continue;
            }
            let next = add(pos, d);
            if blast_resistant(host, next) {
                surround += 1;
            } else if d == [0, -1, 0] {
                return;
            } else if air.is_none() && self.valid_hole(host, next) {
                for d2 in DIRECTIONS {
                    if d2 == d.map(|c| -c) || d2 == [0, 1, 0] {
                        continue;
                    }
                    if !blast_resistant(host, add(next, d2)) {
                        return;
                    }
                    surround += 1;
                }
                air = Some(d);
            }
            match air {
                None if surround == 5 => holes.push((pos, 0)),
                Some(a) if surround == 8 && self.doubles.get() => holes.push((pos, face(a))),
                _ => {}
            }
        }
    }
}

fn is_surrounded(host: &dyn ClientHost, target: EntityRef) -> bool {
    let pos = target.position(host).unwrap_or_default().map(|c| c.floor() as i32);
    HORIZONTAL.iter().all(|&d| blast_resistant(host, add(pos, d)))
}

impl Behaviour for HoleFiller {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.timer = 0;
        self.registered = None;
    }

    fn tick_priorities(&self) -> &'static [i32] {
        &[0, BLOCK_ITERATOR]
    }

    fn tick_pre_at(&mut self, _m: &Module, host: &mut dyn ClientHost, priority: i32) {
        if priority == 0 {
            if self.smart.get() {
                self.set_targets(host);
            }
            self.holes.clear();
            self.registered = None;
            let block = super::find_block(host, &self.blocks);
            if block.found() {
                self.registered = Some(block);
                self.timer -= 1;
            }
            return;
        }
        let Some(block) = self.registered.take() else { return };
        let radius = self.search_radius.get();
        let mut holes = Vec::new();
        utils::block_iterator(host, radius, radius, |pos, _| self.probe(host, pos, &mut holes));
        self.holes = holes;
        if self.timer > 0 || self.holes.is_empty() {
            return;
        }
        let mut count = 0;
        for &(pos, _) in &self.holes {
            if count >= self.blocks_per_tick.get() {
                break;
            }
            if place::place_at(host, pos, block, self.rotate.get().then_some(10), self.swing.get(), true, true) {
                count += 1;
            }
        }
        self.timer = self.place_delay.get();
    }

    fn render_3d(&mut self, _m: &Module, _host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        self.look.draw(self.holes.iter().copied(), self.blocks_per_tick.get(), &mut *event.draw);
    }
}
