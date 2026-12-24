//! `systems.modules.world.VeinMiner`.
use crate::interact;
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{self, Color, Renderer3D, ShapeMode};
use crate::settings::{ListOf, Setting, Settings, boolean, color, int, list};
use mod_api::{ClientHost, HostBlockStates};
use std::collections::HashSet;

crate::meteor_enum!(
    enum ListMode { Whitelist => "Whitelist", Blacklist => "Blacklist" }
);

struct Vein {
    pos: [i32; 3],
    face: [i32; 3],
    block: String,
    mining: bool,
}

struct VeinMiner {
    selected: Setting<Vec<String>>,
    mode: Setting<ListMode>,
    depth: Setting<i32>,
    delay: Setting<i32>,
    rotate: Setting<bool>,
    swing: Setting<bool>,
    render: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    side: Setting<Color>,
    line: Setting<Color>,
    blocks: Vec<Vein>,
    found: HashSet<[i32; 3]>,
    /// Digs started since the last tick.
    started: Vec<([i32; 3], [i32; 3])>,
    tick: i32,
}

pub fn register() {
    crate::modules::add(Info::new(Category::World, "vein-miner", "Mines all nearby blocks with this type"), VeinMiner::new);
}

pub(crate) fn block_id(host: &dyn ClientHost, pos: [i32; 3]) -> Option<String> {
    host.client_session().client_level()?.block(host, pos).map(|b| b.id(host).to_string())
}

/// `Utils.distance` from the eyes less half a block sideways, as the module measures it.
fn distance(host: &dyn ClientHost, to: [i32; 3]) -> f64 {
    let Some(me) = crate::utils::player_entity(host) else { return f64::MAX };
    let (Some(p), Some(eye)) = (me.position(host), me.eye_height(host)) else { return f64::MAX };
    let from = [p[0] - 0.5, p[1] + f64::from(eye), p[2] - 0.5];
    (0..3).map(|i| (from[i] - f64::from(to[i])).powi(2)).sum::<f64>().sqrt()
}

impl VeinMiner {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let r = settings.group("Render");
        VeinMiner {
            selected: g.add(list(
                ListOf::Block,
                "blocks",
                "Which blocks to select.",
                &["minecraft:stone", "minecraft:dirt", "minecraft:grass_block"],
            )),
            mode: g.add(ListMode::setting("mode", "Selection mode.", ListMode::Blacklist)),
            depth: g.add(int("depth", "Amount of iterations used to scan for similar blocks.", 3).min(1).slider(1, 15)),
            delay: g.add(int("delay", "Delay between mining blocks.", 0).min(0).slider(0, 20)),
            rotate: g.add(boolean("rotate", "Sends rotation packets to the server when mining.", true)),
            swing: r.add(boolean("swing-hand", "Swing hand client-side.", true)),
            render: r.add(boolean("render", "Whether or not to render the block being mined.", true)),
            shape_mode: r.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both)),
            side: r.add(color("side-color", "The color of the sides of the blocks being rendered.", renderer::rgba(204, 0, 0, 10))),
            line: r.add(color("line-color", "The color of the lines of the blocks being rendered.", renderer::rgba(204, 0, 0, 255))),
            blocks: Vec::new(),
            found: HashSet::new(),
            started: Vec::new(),
            tick: 0,
        }
    }

    fn mine_nearby(&mut self, host: &dyn ClientHost, block: &str, pos: [i32; 3], face: [i32; 3], depth: i32) {
        if depth <= 0 || !self.found.insert(pos) || distance(host, pos) > interact::block_reach(host) {
            return;
        }
        for y in -1..=1 {
            for z in [1, 0, -1] {
                for x in [1, 0, -1] {
                    if (x, y, z) == (0, 0, 0) {
                        continue;
                    }
                    let next = [pos[0] + x, pos[1] + y, pos[2] + z];
                    if block_id(host, next).as_deref() == Some(block) {
                        self.blocks.push(Vein { pos: next, face, block: block.to_owned(), mining: false });
                        self.mine_nearby(host, block, next, face, depth - 1);
                    }
                }
            }
        }
    }

    /// `onStartBreakingBlock`, a tick later (the block is still there).
    fn take_started(&mut self, host: &dyn ClientHost) {
        for (pos, face) in std::mem::take(&mut self.started) {
            let Some(id) = block_id(host, pos) else { continue };
            let whitelist = self.mode.get() == ListMode::Whitelist;
            if self.selected.with(|l| l.contains(&id)) != whitelist {
                continue;
            }
            self.found.clear();
            if !self.blocks.iter().any(|b| b.pos == pos) {
                self.blocks.push(Vein { pos, face, block: id.clone(), mining: false });
                self.mine_nearby(host, &id, pos, face, self.depth.get());
            }
        }
    }
}

impl Behaviour for VeinMiner {
    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.blocks.clear();
        self.found.clear();
        self.started.clear();
    }

    fn start_breaking(&mut self, _m: &Module, pos: [i32; 3], face: [i32; 3], breakable: bool) -> bool {
        // a held attack starts the same block again and again until it is under way
        if breakable && !self.started.iter().any(|(p, _)| *p == pos) {
            self.started.push((pos, face));
        }
        false
    }

    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.take_started(host);
        let reach = interact::block_reach(host);
        let mut blocks = std::mem::take(&mut self.blocks);
        blocks.retain(|b| {
            let at = std::array::from_fn(|i| b.pos[i] + b.face[i]);
            block_id(host, b.pos).as_deref() == Some(&b.block) && distance(host, at) <= reach
        });
        self.blocks = blocks;
        let Some(first) = self.blocks.first_mut() else { return };
        if self.tick < self.delay.get() && !first.mining {
            self.tick += 1;
            return;
        }
        self.tick = 0;
        if !first.mining {
            interact::attack_swing(self.swing.get());
            first.mining = true;
        }
        let pos = first.pos;
        let swing = self.swing.get();
        match interact::angles_to(host, pos).filter(|_| self.rotate.get()) {
            Some((yaw, pitch)) => crate::rotations::rotate_then(yaw, pitch, 50, move |host: &mut dyn ClientHost| {
                interact::break_block(host, pos, swing);
            }),
            None => {
                interact::break_block(host, pos, swing);
            }
        }
    }

    fn render_3d(&mut self, _m: &Module, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        if !self.render.get() || self.blocks.is_empty() {
            return;
        }
        let Some(level) = host.client_session().client_level() else { return };
        let mut r = Renderer3D::default();
        for b in &self.blocks {
            let shape = level.block_state(host, b.pos).and_then(|s| host.state_outline(s)).unwrap_or_default();
            let mut low = [f64::MAX; 3];
            let mut high = [f64::MIN; 3];
            for s in &shape {
                for i in 0..3 {
                    low[i] = low[i].min(s[i]);
                    high[i] = high[i].max(s[i + 3]);
                }
            }
            if shape.is_empty() {
                (low, high) = ([0.0; 3], [1.0; 3]);
            }
            let p = b.pos.map(f64::from);
            let [min, max] = [std::array::from_fn(|i| p[i] + low[i]), std::array::from_fn(|i| p[i] + high[i])];
            r.boxed(min, max, self.side.get(), self.line.get(), self.shape_mode.get(), 0);
        }
        r.flush(&mut *event.draw);
    }

    fn info_string(&self) -> Option<String> {
        let mode = if self.mode.get() == ListMode::Whitelist { "Whitelist" } else { "Blacklist" };
        Some(format!("{mode} ({})", self.selected.with(|l| l.len())))
    }
}
