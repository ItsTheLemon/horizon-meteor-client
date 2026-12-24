//! `systems.modules.world.Nuker`.
use crate::interact;
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{self, Color, Renderer3D, ShapeMode};
use crate::settings::{Keybind, ListOf, Setting, Settings, boolean, color, double, int, keybind, list};
use mod_api::{ClientHost, HostBlockStates, KeyAction};

crate::meteor_enum!(
    enum Mode { All => "All", Flatten => "Flatten", Smash => "Smash" }
);
crate::meteor_enum!(
    enum SortMode { None => "None", Closest => "Closest", Furthest => "Furthest", TopDown => "TopDown" }
);
crate::meteor_enum!(
    enum Shape { Cube => "Cube", UniformCube => "UniformCube", Sphere => "Sphere" }
);
crate::meteor_enum!(
    enum ListMode { Whitelist => "Whitelist", Blacklist => "Blacklist" }
);

struct Nuker {
    shape: Setting<Shape>,
    mode: Setting<Mode>,
    range: Setting<f64>,
    up: Setting<i32>,
    down: Setting<i32>,
    left: Setting<i32>,
    right: Setting<i32>,
    forward: Setting<i32>,
    back: Setting<i32>,
    walls_range: Setting<f64>,
    delay: Setting<i32>,
    max_blocks: Setting<i32>,
    sort_mode: Setting<SortMode>,
    packet_mine: Setting<bool>,
    suitable_tools: Setting<bool>,
    interact: Setting<bool>,
    rotate: Setting<bool>,
    list_mode: Setting<ListMode>,
    blacklist: Setting<Vec<String>>,
    whitelist: Setting<Vec<String>>,
    select_bind: Setting<Keybind>,
    swing: Setting<bool>,
    bounding_box: Setting<bool>,
    box_mode: Setting<ShapeMode>,
    box_side: Setting<Color>,
    box_line: Setting<Color>,
    broken_blocks: Setting<bool>,
    break_mode: Setting<ShapeMode>,
    side: Setting<Color>,
    line: Setting<Color>,

    blocks: Vec<[i32; 3]>,
    interacted: std::collections::HashSet<[i32; 3]>,
    first_block: bool,
    last_block: [i32; 3],
    timer: i32,
    no_block_timer: i32,
    pos1: [i32; 3],
    pos2: [i32; 3],
    max_h: i32,
    max_v: i32,
}

pub fn register() {
    crate::modules::add(Info::new(Category::World, "nuker", "Breaks blocks around you."), Nuker::new);
}

impl Nuker {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let wl = settings.group("Whitelist");
        let rg = settings.group("Render");
        let shape = g.add(Shape::setting("shape", "The shape of nuking algorithm.", Shape::Sphere));
        let mode = g.add(Mode::setting("mode", "The way the blocks are broken.", Mode::Flatten));
        let s = shape.clone();
        let range = g.add(double("range", "The break range.", 4.0).min(0).visible(move || s.get() != Shape::Cube));
        let cube = |name| {
            let s = shape.clone();
            g.add(int(name, "The break range.", 1).min(0).visible(move || s.get() == Shape::Cube))
        };
        let (up, down, left, right, forward, back) =
            (cube("up"), cube("down"), cube("left"), cube("right"), cube("forward"), cube("back"));
        let walls_range = g.add(double("walls-range", "Range in which to break when behind blocks.", 4.0).min(0).slider_max(6));
        let delay = g.add(int("delay", "Delay in ticks between breaking blocks.", 0));
        let max_blocks = g.add(
            int("max-blocks-per-tick", "Maximum blocks to try to break per tick. Useful when insta mining.", 1).min(1),
        );
        let sort_mode = g.add(SortMode::setting("sort-mode", "The blocks you want to mine first.", SortMode::Closest));
        let packet_mine = g.add(boolean("packet-mine", "Attempt to instamine everything at once.", false));
        let suitable_tools =
            g.add(boolean("only-suitable-tools", "Only mines when using an appropriate for the block.", false));
        let interact = g.add(boolean("interact", "Interacts with the block instead of mining.", false));
        let rotate = g.add(boolean("rotate", "Rotates server-side to the block being mined.", true));
        let list_mode = wl.add(ListMode::setting("list-mode", "Selection mode.", ListMode::Blacklist));
        let l = list_mode.clone();
        let blacklist = wl.add(
            list(ListOf::Block, "blacklist", "The blocks you don't want to mine.", &[])
                .visible(move || l.get() == ListMode::Blacklist),
        );
        let l = list_mode.clone();
        let whitelist = wl.add(
            list(ListOf::Block, "whitelist", "The blocks you want to mine.", &[])
                .visible(move || l.get() == ListMode::Whitelist),
        );
        let select_bind = wl.add(keybind(
            "select-block-bind",
            "Adds targeted block to list when this button is pressed.",
            Keybind::none(),
        ));
        let swing = rg.add(boolean("swing", "Whether to swing hand client-side.", true));
        let bounding_box = rg.add(boolean("bounding-box", "Enable rendering bounding box for Cube and Uniform Cube.", true));
        let box_mode =
            rg.add(ShapeMode::setting("nuke-box-mode", "How the shape for the bounding box is rendered.", ShapeMode::Both));
        let box_side =
            rg.add(color("side-color", "The side color of the bounding box.", renderer::rgba(16, 106, 144, 100)));
        let box_line =
            rg.add(color("line-color", "The line color of the bounding box.", renderer::rgba(16, 106, 144, 255)));
        let broken_blocks =
            rg.add(boolean("broken-blocks", "Enable rendering bounding box for Cube and Uniform Cube.", true));
        let v = broken_blocks.clone();
        let break_mode = rg.add(
            ShapeMode::setting("nuke-block-mode", "How the shapes for broken blocks are rendered.", ShapeMode::Both)
                .visible(move || v.get()),
        );
        let v = broken_blocks.clone();
        let side = rg.add(
            color("side-color", "The side color of the target block rendering.", renderer::rgba(255, 0, 0, 80))
                .visible(move || v.get()),
        );
        let v = broken_blocks.clone();
        let line = rg.add(
            color("line-color", "The line color of the target block rendering.", renderer::rgba(255, 0, 0, 255))
                .visible(move || v.get()),
        );
        Nuker {
            shape, mode, range, up, down, left, right, forward, back, walls_range, delay, max_blocks, sort_mode,
            packet_mine, suitable_tools, interact, rotate, list_mode, blacklist, whitelist, select_bind, swing,
            bounding_box, box_mode, box_side, box_line, broken_blocks, break_mode, side, line,
            blocks: Vec::new(),
            interacted: Default::default(),
            first_block: true,
            last_block: [0; 3],
            timer: 0,
            no_block_timer: 0,
            pos1: [0; 3],
            pos2: [0; 3],
            max_h: 0,
            max_v: 0,
        }
    }

    /// `breakBlock`; with `rotate` it waits for the movement packet that faces the block.
    fn break_block(&mut self, host: &mut dyn ClientHost, pos: [i32; 3]) {
        let (interact_with, packet, swing) = (self.interact.get(), self.packet_mine.get(), self.swing.get());
        if interact_with {
            self.interacted.insert(pos);
        }
        let act = move |host: &mut dyn ClientHost| {
            if interact_with {
                interact::interact_block(host, pos, swing);
            } else if packet {
                interact::packet_mine(host, pos, swing);
            } else {
                interact::break_block(host, pos, swing);
            }
        };
        match interact::angles_to(host, pos).filter(|_| self.rotate.get()) {
            Some((yaw, pitch)) => crate::rotations::rotate_then(yaw, pitch, 0, act),
            None => act(host),
        }
    }

    fn add_targeted(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if crate::screen_id(host).is_some() {
            return;
        }
        let Some(mod_api::CrosshairTarget::Block { pos, .. }) = host.crosshair_target() else { return };
        let pos = [pos.x, pos.y, pos.z];
        let Some(block) = host.client_session().client_level().and_then(|l| l.block(host, pos)) else { return };
        let id = block.id(host);
        let whitelisting = self.list_mode.get() == ListMode::Whitelist;
        let setting = if whitelisting { &self.whitelist } else { &self.blacklist };
        let mut blocks = setting.get();
        let mode = if whitelisting { "Whitelist" } else { "Blacklist" };
        let name = crate::utils::names::block(host, &id);
        let message = if let Some(at) = blocks.iter().position(|b| *b == id) {
            blocks.remove(at);
            format!("Removed {name} from {mode}")
        } else {
            blocks.push(id);
            format!("Added {name} to {mode}")
        };
        setting.set(blocks);
        m.info(host, &message);
    }

    /// The blocks `onTickPre` collects, in `BlockIterator`'s order.
    fn collect(&mut self, host: &dyn ClientHost, center: [f64; 3], player_block: [i32; 3], h: i32, v: i32) {
        let Some(level) = host.client_session().client_level() else { return };
        let Some(e) = crate::utils::me(host) else { return };
        let [px, py, pz] = center;
        let range_sq = self.range.get().powi(2);
        let r = self.range.get().round() as i32;
        let (shape, mode, interact) = (self.shape.get(), self.mode.get(), self.interact.get());
        let states = host.block_states();
        let creative = interact::is_creative(host);
        let held = host.local_held_stack(mod_api::Hand::Main);
        let whitelisting = self.list_mode.get() == ListMode::Whitelist;
        let listed = if whitelisting { self.whitelist.get() } else { self.blacklist.get() };
        let walls_sq = self.walls_range.get().powi(2);
        // the box of the cube shape, in block centres
        let mid = |i: usize| {
            let (a, b) = (self.pos1[i] as f64 + 0.5, self.pos2[i] as f64 + 0.5);
            (a.min(b), a.max(b))
        };
        let bounds = [mid(0), mid(1), mid(2)];
        let eye = e.eye_position(host);
        let [ox, oy, oz] = player_block;
        let (x1, x2, y1, y2, z1, z2) = (ox - h, ox + h, oy - v, oy + v, oz - h, oz + h);
        for cx in (x1 >> 4)..=(x2 >> 4) {
            for cz in (z1 >> 4)..=(z2 >> 4) {
                for sy in (y1 >> 4)..=(y2 >> 4) {
                    for y in y1.max(sy << 4)..=y2.min((sy << 4) + 15) {
                        for z in z1.max(cz << 4)..=z2.min((cz << 4) + 15) {
                            for x in x1.max(cx << 4)..=x2.min((cx << 4) + 15) {
                                let pos = [x, y, z];
                                let c = [x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5];
                                let d_sq = (c[0] - px).powi(2) + (c[1] - py).powi(2) + (c[2] - pz).powi(2);
                                match shape {
                                    Shape::Sphere if d_sq > range_sq => continue,
                                    Shape::UniformCube
                                        if (x - ox).abs().max((y - oy).abs()).max((z - oz).abs()) >= r =>
                                    {
                                        continue;
                                    }
                                    // AABB.contains: the far faces are outside
                                    Shape::Cube
                                        if (0..3).any(|i| c[i] < bounds[i].0 || c[i] >= bounds[i].1) =>
                                    {
                                        continue;
                                    }
                                    _ => {}
                                }
                                if mode == Mode::Flatten && f64::from(y) + 0.5 < py {
                                    continue;
                                }
                                let Some(state) = level.block_state(host, pos) else { continue };
                                let hardness = states.destroy_speed(state);
                                if mode == Mode::Smash && hardness != Some(0.0) {
                                    continue;
                                }
                                if self.suitable_tools.get()
                                    && !interact
                                    && !held.as_ref().is_some_and(|s| states.is_correct_tool_for_drops(state, s) == Some(true))
                                {
                                    continue;
                                }
                                if !interact {
                                    if !creative && hardness.is_some_and(|s| s < 0.0) {
                                        continue;
                                    }
                                    if !interact::has_outline(host, state) {
                                        continue;
                                    }
                                }
                                // isOutOfRange
                                if d_sq > walls_sq
                                    && eye.is_some()
                                    && interact::behind_blocks(host, pos)
                                {
                                    continue;
                                }
                                let Some(id) = level.block(host, pos).map(|b| b.id(host)) else { continue };
                                if listed.contains(&id) != whitelisting {
                                    continue;
                                }
                                if interact && self.interacted.contains(&pos) {
                                    continue;
                                }
                                self.blocks.push(pos);
                            }
                        }
                    }
                }
            }
        }
    }
}

impl Behaviour for Nuker {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.first_block = true;
        self.timer = 0;
        self.no_block_timer = 0;
        self.interacted.clear();
    }

    fn key(&mut self, m: &Module, host: &mut dyn ClientHost, event: &mod_api::InputKeyEvent<'_>) {
        if event.action == KeyAction::Press && self.select_bind.get().matches(event.key, event.modifiers) {
            self.add_targeted(m, host);
        }
    }

    fn mouse_button(&mut self, m: &Module, host: &mut dyn ClientHost, key: &str, pressed: bool) {
        if pressed && self.select_bind.get().matches(key, 0) {
            self.add_targeted(m, host);
        }
    }

    fn render_3d(&mut self, _: &Module, _: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        if self.bounding_box.get() && self.shape.get() != Shape::Sphere && self.mode.get() != Mode::Smash {
            let a = [0, 1, 2].map(|i| f64::from(self.pos1[i].min(self.pos2[i])));
            let b = [0, 1, 2].map(|i| f64::from(self.pos1[i].max(self.pos2[i])));
            let mut r = Renderer3D::default();
            r.boxed(a, b, self.box_side.get(), self.box_line.get(), self.box_mode.get(), 0);
            r.flush(&mut *event.draw);
        }
    }

    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        // BlockBreakingCooldownEvent: no cooldown while this is on
        interact::reset_destroy_delay();
        if self.timer > 0 {
            self.timer -= 1;
            return;
        }
        let Some(e) = crate::utils::me(host) else { return };
        let Some(p) = e.position(host) else { return };
        let [px, py, pz] = p;
        let player_block = p.map(|c| c.floor() as i32);
        let r = self.range.get().round() as i32;
        let mut px_ = px;
        let mut pz_ = pz;
        let floor = |v: [f64; 3]| v.map(|c| c.floor() as i32);
        let (h, v);
        if self.shape.get() == Shape::UniformCube {
            px_ += 1.0; // weird position stuff
            let rf = f64::from(r);
            self.pos1 = floor([px_ - rf, py - rf + 1.0, pz - rf + 1.0]);
            self.pos2 = floor([px_ + rf - 1.0, py + rf, pz + rf]);
            self.max_h = 0;
            self.max_v = 0;
            h = r + 1;
            v = r;
        } else {
            let yaw = host.local_rotation().map_or(0.0, |r| r[0]);
            let direction = (f64::from(yaw) / 90.0 + 0.5).floor() as i64 & 3;
            let [up, down, left, right, forward, back] =
                [&self.up, &self.down, &self.left, &self.right, &self.forward, &self.back].map(|s| s.get());
            let low = py.ceil() - f64::from(down);
            let high = (py + f64::from(up) + 1.0).ceil();
            let f = f64::from;
            match direction {
                0 => {
                    // south
                    pz_ += 1.0;
                    px_ += 1.0;
                    self.pos1 = floor([px_ - f(right + 1), low, pz_ - f(back + 1)]);
                    self.pos2 = floor([px_ + f(left), high, pz_ + f(forward)]);
                }
                1 => {
                    // west
                    self.pos1 = floor([px_ - f(forward), low, pz_ - f(right)]);
                    self.pos2 = floor([px_ + f(back) + 1.0, high, pz_ + f(left) + 1.0]);
                }
                2 => {
                    // north
                    px_ += 1.0;
                    pz_ += 1.0;
                    self.pos1 = floor([px_ - f(left + 1), low, pz_ - f(forward + 1)]);
                    self.pos2 = floor([px_ + f(right), high, pz_ + f(back)]);
                }
                _ => {
                    // east
                    px_ += 1.0;
                    self.pos1 = floor([px_ - f(back + 1), low, pz_ - f(left)]);
                    self.pos2 = floor([px_ + f(forward), high, pz_ + f(right) + 1.0]);
                }
            }
            self.max_h = 1 + back.max(right).max(forward).max(left);
            self.max_v = 1 + up.max(down);
            h = (self.range.get() + 1.0).ceil() as i32;
            v = self.range.get().ceil() as i32;
        }
        if self.mode.get() == Mode::Flatten {
            self.pos1[1] = (py + 0.5).floor() as i32;
        }
        self.collect(host, p, player_block, h.max(self.max_h), v.max(self.max_v));

        let dist = |b: &[i32; 3]| {
            (f64::from(b[0]) + 0.5 - px).powi(2) + (f64::from(b[1]) + 0.5 - py).powi(2) + (f64::from(b[2]) + 0.5 - pz).powi(2)
        };
        match self.sort_mode.get() {
            SortMode::TopDown => self.blocks.sort_by_key(|b| -b[1]),
            SortMode::Closest => self.blocks.sort_by(|a, b| dist(a).total_cmp(&dist(b))),
            SortMode::Furthest => self.blocks.sort_by(|a, b| dist(b).total_cmp(&dist(a))),
            SortMode::None => {}
        }
        let Some(&first) = self.blocks.first() else {
            self.interacted.clear();
            if self.no_block_timer >= self.delay.get() {
                self.first_block = true;
            }
            self.no_block_timer += 1;
            return;
        };
        self.no_block_timer = 0;
        if !self.first_block && self.last_block != first {
            self.timer = self.delay.get();
            self.first_block = false;
            self.last_block = first;
            if self.timer > 0 {
                return;
            }
        }
        let mut blocks = std::mem::take(&mut self.blocks);
        for (count, &block) in blocks.iter().enumerate() {
            if count as i32 >= self.max_blocks.get() {
                break;
            }
            let insta = interact::can_insta_break(host, block);
            interact::reset_destroy_delay();
            self.break_block(host, block);
            if self.broken_blocks.get() {
                renderer::render_ticking_block(block, self.side.get(), self.line.get(), self.break_mode.get(), 8);
            }
            self.last_block = block;
            if !insta && !self.packet_mine.get() {
                break;
            }
        }
        self.first_block = false;
        blocks.clear();
        self.blocks = blocks;
    }
}
