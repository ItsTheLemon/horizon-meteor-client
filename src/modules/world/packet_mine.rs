//! `systems.modules.world.PacketMine`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{self, Color, Renderer3D, ShapeMode};
use crate::settings::{Setting, Settings, boolean, color, int};
use crate::{interact, inv};
use mod_api::{ClientHost, HostBlockStates, Identifier};

struct Mining {
    pos: [i32; 3],
    face: [i32; 3],
    block: Option<String>,
    timer: i32,
    start: u32,
    mining: bool,
    /// `progress()` as of the last tick (the game is only asked during ticks).
    progress: f64,
}

struct PacketMine {
    delay: Setting<i32>,
    rotate: Setting<bool>,
    auto_switch: Setting<bool>,
    not_on_use: Setting<bool>,
    obscure: Setting<bool>,
    render: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    ready_side: Setting<Color>,
    ready_line: Setting<Color>,
    side: Setting<Color>,
    line: Setting<Color>,
    blocks: Vec<Mining>,
    ticks: u32,
    swapped: bool,
    update_slot: bool,
    /// The selected hotbar slot, read each tick.
    selected: u8,
}

thread_local! {
    static QUEUED: std::cell::RefCell<Vec<[i32; 3]>> = Default::default();
}

/// `isMiningBlock`.
pub fn is_mining(pos: [i32; 3]) -> bool {
    QUEUED.with_borrow(|q| q.contains(&pos))
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::World, "packet-mine", "Sends packets to mine blocks without the mining animation."),
        PacketMine::new,
    );
}

impl PacketMine {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let r = settings.group("Render");
        let delay = g.add(int("delay", "Delay between mining blocks in ticks.", 1).min(0));
        let rotate = g.add(boolean("rotate", "Sends rotation packets to the server when mining.", true));
        let auto_switch = g.add(boolean(
            "auto-switch",
            "Automatically switches to the best tool when the block is ready to be mined instantly.",
            false,
        ));
        let a = auto_switch.clone();
        let not_on_use = g.add(boolean("not-on-use", "Won't auto switch if you're using an item.", true).visible(move || a.get()));
        let obscure = g.add(boolean(
            "obscure-breaking-progress",
            "Spams abort breaking packets to obscure the block mining progress from other players. Does not hide it perfectly.",
            false,
        ));
        PacketMine {
            delay, rotate, auto_switch, not_on_use, obscure,
            render: r.add(boolean("render", "Whether or not to render the block being mined.", true)),
            shape_mode: r.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both)),
            ready_side: r.add(color(
                "ready-side-color", "The color of the sides of the blocks that can be broken.", renderer::rgba(0, 204, 0, 10))),
            ready_line: r.add(color(
                "ready-line-color", "The color of the lines of the blocks that can be broken.", renderer::rgba(0, 204, 0, 255))),
            side: r.add(color("side-color", "The color of the sides of the blocks being rendered.", renderer::rgba(204, 0, 0, 10))),
            line: r.add(color("line-color", "The color of the lines of the blocks being rendered.", renderer::rgba(204, 0, 0, 255))),
            blocks: Vec::new(),
            ticks: 0,
            swapped: false,
            update_slot: false,
            selected: 0,
        }
    }

    /// `progress()`: how far the server is with it, at the fastest tool's speed.
    fn progress(&self, b: &Mining) -> f64 {
        if !b.mining {
            return 0.0;
        }
        let selected = interact::fastest_tool(b.pos).unwrap_or(self.selected);
        f64::from(interact::break_delta(selected, b.pos)) * f64::from(self.ticks - b.start + 1)
    }

    /// `sendMinePackets` of the first queued block.
    fn send_mine_packets(&mut self) {
        let (ticks, obscure) = (self.ticks, self.obscure.get());
        let Some(b) = self.blocks.first_mut() else { return };
        if b.timer <= 0 {
            if !b.mining {
                interact::destroy_action(b.pos, b.face, 0);
                interact::destroy_action(b.pos, b.face, 3);
                b.mining = true;
                b.start = ticks;
            }
        } else {
            b.timer -= 1;
        }
        if b.mining && obscure {
            interact::destroy_action(b.pos, b.face, 2);
        }
    }

    fn send_slot(host: &mut dyn ClientHost, slot: i32) {
        if let Ok(id) = Identifier::parse("minecraft:set_carried_item") {
            let body = (slot as i16).to_be_bytes().to_vec();
            let _ = host.send_packet(mod_api::ServerboundPlayPacket::new(id, body));
        }
    }
}

fn block_id(host: &dyn ClientHost, pos: [i32; 3]) -> Option<String> {
    host.client_session().client_level()?.block(host, pos).map(|b| b.id(host).to_string())
}

impl Behaviour for PacketMine {
    fn rotated(&mut self, _: &Module, _: &mut dyn ClientHost, _: i32) {
        self.send_mine_packets();
    }

    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.swapped = false;
    }

    fn on_deactivate(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.blocks.clear();
        QUEUED.set(Vec::new());
        crate::modules::render::break_indicators::set_packet_blocks(Vec::new());
        if std::mem::take(&mut self.update_slot) {
            let slot = inv::selected(host);
            Self::send_slot(host, slot);
        }
    }

    fn start_breaking(&mut self, _m: &Module, pos: [i32; 3], face: [i32; 3], breakable: bool) -> bool {
        if !breakable {
            return false;
        }
        self.swapped = false;
        if !self.blocks.iter().any(|b| b.pos == pos) {
            self.blocks.push(Mining { pos, face, block: None, timer: self.delay.get(), start: 0, mining: false, progress: 0.0 });
        }
        true
    }

    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.ticks = self.ticks.wrapping_add(1);
        self.selected = inv::selected(host) as u8;
        for b in &mut self.blocks {
            if b.block.is_none() {
                b.block = block_id(host, b.pos);
            }
        }
        // shouldRemove: broken, long overdue, or out of reach
        let ticks = self.ticks;
        let mut kept = Vec::new();
        for b in std::mem::take(&mut self.blocks) {
            let broken = block_id(host, b.pos) != b.block;
            let timeout = self.progress(&b) > 2.0 && ticks - b.start > 50;
            let at = std::array::from_fn(|i| f64::from(b.pos[i] + b.face[i]));
            if !broken && !timeout && interact::within_reach(host, at) {
                kept.push(b);
            }
        }
        self.blocks = kept;
        QUEUED.set(self.blocks.iter().map(|b| b.pos).collect());
        if self.update_slot {
            let slot = inv::selected(host);
            Self::send_slot(host, slot);
            self.update_slot = false;
            self.swapped = false;
        }
        for i in 0..self.blocks.len() {
            self.blocks[i].progress = self.progress(&self.blocks[i]);
        }
        if !self.blocks.is_empty() {
            // with `rotate` the packets wait for the movement packet that faces the block
            let angles = interact::angles_to(host, self.blocks[0].pos).filter(|_| self.rotate.get());
            match angles {
                Some((yaw, pitch)) => {
                    crate::rotations::rotate_with(yaw, pitch, 50, false, Some(crate::rotations::call("packet-mine", 0)));
                }
                None => self.send_mine_packets(),
            }
            let using = self.not_on_use.get() && host.local_item_use().is_some();
            if self.progress(&self.blocks[0]) >= 1.0 && !self.swapped && self.auto_switch.get() && !using {
                let Some(slot) = interact::fastest_tool(self.blocks[0].pos) else { return };
                if i32::from(slot) == inv::selected(host) {
                    return;
                }
                Self::send_slot(host, i32::from(slot));
                self.swapped = true;
                self.update_slot = true;
            }
        }
        let shown = self.blocks.iter().filter(|b| b.mining).map(|b| (b.pos, b.progress)).collect();
        crate::modules::render::break_indicators::set_packet_blocks(shown);
    }

    fn render_3d(&mut self, _m: &Module, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        if !self.render.get() || self.blocks.is_empty() {
            return;
        }
        let Some(level) = host.client_session().client_level() else { return };
        let indicators = crate::modules::get("break-indicators").is_some_and(|m| m.is_active());
        let mut r = Renderer3D::default();
        for b in &self.blocks {
            if indicators && b.mining {
                continue;
            }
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
            let ready = b.progress >= 1.0;
            let (side, line) = if ready {
                (self.ready_side.get(), self.ready_line.get())
            } else {
                (self.side.get(), self.line.get())
            };
            r.boxed(min, max, side, line, self.shape_mode.get(), 0);
        }
        r.flush(&mut *event.draw);
    }
}
