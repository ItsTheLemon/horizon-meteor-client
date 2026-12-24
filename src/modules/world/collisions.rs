//! `systems.modules.world.Collisions`. The shapes come from `native/sync.rs`, the border from
//! `mixin/world/player_border.rs`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, list};
use crate::motion::{Me, PlayerMove};
use mod_api::{ClientHost, Flow};
use std::cell::Cell;

#[derive(Clone)]
struct Collisions {
    blocks: Setting<Vec<String>>,
    magma: Setting<bool>,
    unloaded_chunks: Setting<bool>,
    ignore_border: Setting<bool>,
}

thread_local! {
    /// The vehicle before this tick, and whether it goes back there.
    static VEHICLE: Cell<Option<[f64; 3]>> = const { Cell::new(None) };
    static BACK: Cell<bool> = const { Cell::new(false) };
    static COLLISIONS: std::cell::OnceCell<Collisions> = const { std::cell::OnceCell::new() };
}

/// Whether the player's own moves are looked at.
pub fn listening() -> bool {
    crate::modules::is_active("collisions") && COLLISIONS.with(|c| c.get().is_some_and(|c| c.unloaded_chunks.get()))
}

/// What the game's own collisions ask: the blocks with a full box, whether the air over magma has one,
/// and whether the world border has none.
pub struct Shapes {
    pub blocks: Vec<String>,
    pub magma: bool,
    pub ignore_border: bool,
}

pub fn shapes() -> Option<Shapes> {
    if !crate::modules::is_active("collisions") {
        return None;
    }
    COLLISIONS.with(|c| {
        c.get().map(|c| Shapes {
            blocks: c.blocks.get(),
            magma: c.magma.get(),
            ignore_border: c.ignore_border.get(),
        })
    })
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::World, "collisions", "Adds collision boxes to certain blocks/areas."),
        |settings: &Settings| {
            let g = settings.default_group();
            let blocks = g.add(list(ListOf::Block, "blocks", "What blocks should be added collision box.", &[]).filter(crate::filters::collisions));
            let magma = g.add(boolean("magma", "Prevents you from walking over magma blocks.", false));
            let unloaded_chunks = g.add(boolean("unloaded-chunks", "Stops you from going into unloaded chunks.", false));
            let ignore_border = g.add(boolean("ignore-border", "Removes world border collision.", false));
            let module = Collisions { blocks, magma, unloaded_chunks, ignore_border };
            COLLISIONS.with(|c| c.set(module.clone()).ok());
            module
        },
    );
}

impl Behaviour for Collisions {
    fn tick_pre(&mut self, _: &Module, _: &mut dyn ClientHost) {
        VEHICLE.set(crate::client::vehicle());
        BACK.set(false);
    }
    fn tick_post(&mut self, _: &Module, _: &mut dyn ClientHost) {
        if let Some(at) = VEHICLE.take().filter(|_| BACK.take()) {
            crate::client::set_vehicle_position(at);
        }
    }

    fn player_move(&mut self, _: &Module, me: Me, e: &mut PlayerMove) {
        let at = me.body().pos;
        let chunk = |i: usize| ((at[i] + e.movement[i]) as i32) >> 4;
        if self.unloaded_chunks.get() && !me.has_chunk(chunk(0), chunk(2)) {
            e.movement = [0.0, e.movement[1], 0.0];
        }
    }

    fn packet_send(&mut self, _: &Module, host: &dyn ClientHost, event: &mut mod_api::ClientPacketSendEvent<'_>) -> Flow {
        let id = event.packet.id.to_string();
        if !self.unloaded_chunks.get() || !(id.starts_with("minecraft:move_player_") || id == "minecraft:move_vehicle") {
            return Flow::Continue;
        }
        let Some(p) = crate::utils::me(host).and_then(|e| e.position(host)) else { return Flow::Continue };
        let chunk = [(p[0] as i32) >> 4, (p[2] as i32) >> 4];
        let loaded = host
            .client_session()
            .client_level()
            .and_then(|l| l.loaded_chunks(host))
            .is_none_or(|all| all.iter().any(|c| c.pos() == chunk));
        if loaded {
            return Flow::Continue;
        }
        BACK.set(id == "minecraft:move_vehicle");
        Flow::Cancel
    }
}
