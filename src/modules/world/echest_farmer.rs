//! `systems.modules.world.EChestFarmer`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{self, Color, Renderer3D, ShapeMode};
use crate::settings::{Setting, Settings, boolean, color, int};
use crate::{interact, inv, place};
use mod_api::{ClientHost, CrosshairTarget, HostBlockStates};

struct EChestFarmer {
    self_toggle: Setting<bool>,
    ignore_existing: Setting<bool>,
    amount: Setting<i32>,
    swing: Setting<bool>,
    render: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    side: Setting<Color>,
    line: Setting<Color>,
    target: Option<[i32; 3]>,
    start_count: i32,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::World, "echest-farmer", "Places and breaks EChests to farm obsidian."),
        EChestFarmer::new,
    );
}

impl EChestFarmer {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let r = settings.group("Render");
        let self_toggle = g.add(boolean("self-toggle", "Disables when you reach the desired amount of obsidian.", false));
        let t = self_toggle.clone();
        let ignore_existing = g.add(
            boolean("ignore-existing", "Ignores existing obsidian in your inventory and mines the total target amount.", true)
                .visible(move || t.get()),
        );
        let t = self_toggle.clone();
        let amount = g.add(
            int("amount", "The amount of obsidian to farm.", 64).range(8, 512).slider(8, 128).visible(move || t.get()),
        );
        EChestFarmer {
            self_toggle, ignore_existing, amount,
            swing: r.add(boolean("swing-hand", "Swing hand client-side.", true)),
            render: r.add(boolean("render", "Renders a block overlay where the obsidian will be placed.", true)),
            shape_mode: r.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both)),
            side: r.add(color("side-color", "The color of the sides of the blocks being rendered.", renderer::rgba(204, 0, 0, 50))),
            line: r.add(color("line-color", "The color of the lines of the blocks being rendered.", renderer::rgba(204, 0, 0, 255))),
            target: None,
            start_count: 0,
        }
    }
}

fn obsidian(host: &dyn ClientHost) -> i32 {
    inv::find(host, &|s| inv::is(host, s, "minecraft:obsidian")).count as i32
}

fn block_id(host: &dyn ClientHost, pos: [i32; 3]) -> String {
    host.client_session()
        .client_level()
        .and_then(|l| l.block(host, pos))
        .map(|b| b.id(host).to_string())
        .unwrap_or_default()
}

fn replaceable(host: &dyn ClientHost, pos: [i32; 3]) -> bool {
    host.client_session()
        .client_level()
        .and_then(|l| l.block_state(host, pos))
        .and_then(|s| host.block_states().replaceable(s))
        .unwrap_or(false)
}

impl Behaviour for EChestFarmer {
    fn on_activate(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.target = None;
        self.start_count = obsidian(host);
    }

    fn on_deactivate(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        inv::swap_back(host);
    }

    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let target = match self.target {
            Some(t) => t,
            None => {
                let Some(CrosshairTarget::Block { pos, .. }) = host.crosshair_target() else { return };
                let above = [pos.x, pos.y + 1, pos.z];
                if !replaceable(host, above) && block_id(host, above) != "minecraft:ender_chest" {
                    return;
                }
                self.target = Some(above);
                above
            }
        };
        if !interact::within_reach(host, target.map(f64::from)) {
            m.error(host, "Target block pos out of reach.");
            self.target = None;
            return;
        }
        let farmed = obsidian(host) - if self.ignore_existing.get() { self.start_count } else { 0 };
        if self.self_toggle.get() && farmed >= self.amount.get() {
            inv::swap_back(host);
            m.queue_toggle();
            return;
        }
        if block_id(host, target) == "minecraft:ender_chest" {
            let mut best = (-1.0, -1);
            for slot in 0..9 {
                if inv::stack(host, slot).is_some_and(|s| inv::has_enchantment(&s, "minecraft:silk_touch")) {
                    continue;
                }
                let score = interact::tool(slot as u8, target).1;
                if score > best.0 {
                    best = (score, slot);
                }
            }
            if best.1 == -1 {
                return;
            }
            inv::swap(host, best.1, true);
            interact::break_block(host, target, self.swing.get());
        }
        if replaceable(host, target) {
            let echest = inv::find_in_hotbar(host, &|s| inv::is(host, s, "minecraft:ender_chest"));
            if !echest.found() {
                m.error(host, "No Echests in hotbar, disabling");
                m.queue_toggle();
                return;
            }
            place::place_at(host, target, echest, Some(0), true, true, true);
        }
    }

    fn render_3d(&mut self, _m: &Module, _host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let Some(target) = self.target.filter(|&t| self.render.get() && !super::packet_mine::is_mining(t)) else { return };
        let p = target.map(f64::from);
        let min = [p[0] + 1.0 / 16.0, p[1], p[2] + 1.0 / 16.0];
        let max = [p[0] + 15.0 / 16.0, p[1] + 14.0 / 16.0, p[2] + 15.0 / 16.0];
        let mut r = Renderer3D::default();
        r.boxed(min, max, self.side.get(), self.line.get(), self.shape_mode.get(), 0);
        r.flush(&mut *event.draw);
    }
}
