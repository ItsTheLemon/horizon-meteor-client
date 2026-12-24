//! `systems.modules.world.SpawnProofer`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, double, int, list};
use crate::{interact, inv, place, utils};
use mod_api::{ClientHost, HostBlockStates, LightLayer};

crate::meteor_enum!(
    enum Mode { Always => "Always", Potential => "Potential", Both => "Both" }
);

#[derive(PartialEq)]
enum MobSpawn {
    Never,
    Potential,
    Always,
}

struct SpawnProofer {
    delay: Setting<i32>,
    range: Setting<f64>,
    walls_range: Setting<f64>,
    per_tick: Setting<i32>,
    light_level: Setting<i32>,
    blocks: Setting<Vec<String>>,
    mode: Setting<Mode>,
    rotate: Setting<bool>,
    spawns: Vec<[i32; 3]>,
    timer: i32,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::World, "spawn-proofer", "Automatically spawnproofs unlit areas."),
        SpawnProofer::new,
    );
}

/// `BlockUtils.isValidSpawnBlock`.
fn spawn_block(host: &dyn ClientHost, state: mod_api::BlockState) -> bool {
    let id = state.block().id(host).to_string();
    let id = id.strip_prefix("minecraft:").unwrap_or(&id);
    if matches!(id, "bedrock" | "barrier" | "glass" | "tinted_glass" | "scaffolding")
        || id.ends_with("_stained_glass")
        || id.ends_with("copper_grate")
    {
        return false;
    }
    if id == "soul_sand" || id == "mud" {
        return true;
    }
    if id.ends_with("_slab") || id.ends_with("_stairs") {
        let full = host.block_state_string(state).unwrap_or_default();
        if (id.ends_with("_slab") && full.contains("type=top")) || (id.ends_with("_stairs") && full.contains("half=top")) {
            return true;
        }
    }
    host.block_states().is_solid_render(state).unwrap_or(false)
}

fn mob_spawn(host: &dyn ClientHost, pos: [i32; 3], state: mod_api::BlockState, limit: i32) -> MobSpawn {
    let Some(level) = host.client_session().client_level() else { return MobSpawn::Never };
    let air = host.block_states().is_air(state).unwrap_or(false);
    let snow = || {
        state.block().id(host).to_string() == "minecraft:snow"
            && host.block_state_string(state).is_some_and(|s| s.contains("layers=1"))
    };
    if !air && !snow() {
        return MobSpawn::Never;
    }
    let below = level.block_state(host, [pos[0], pos[1] - 1, pos[2]]);
    if !below.is_some_and(|s| spawn_block(host, s)) {
        return MobSpawn::Never;
    }
    if level.brightness(host, LightLayer::Block, pos).unwrap_or(0) > limit {
        MobSpawn::Never
    } else if level.brightness(host, LightLayer::Sky, pos).unwrap_or(0) > limit {
        MobSpawn::Potential
    } else {
        MobSpawn::Always
    }
}

/// `getMaxLocalRawBrightness`.
fn raw_brightness(host: &dyn ClientHost, pos: [i32; 3]) -> i32 {
    let Some(level) = host.client_session().client_level() else { return 0 };
    let block = level.brightness(host, LightLayer::Block, pos).unwrap_or(0);
    let sky = level.brightness(host, LightLayer::Sky, pos).unwrap_or(0);
    block.max(sky - level.get_sky_darken(host).unwrap_or(0))
}

impl SpawnProofer {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        SpawnProofer {
            delay: g.add(int("place-delay", "The tick delay between placing blocks.", 1).range(0, 10)),
            range: g.add(double("place-range", "How far away from the player you can place a block.", 4.5).min(0).slider_max(6)),
            walls_range: g.add(
                double("walls-range", "How far away from the player you can place a block behind walls.", 4.5)
                    .min(0)
                    .slider_max(6),
            ),
            per_tick: g.add(int("blocks-per-tick", "How many blocks to place in one tick.", 1).min(1)),
            light_level: g.add(
                int("light-level", "Light levels to spawn proof. Old spawning light: 7.", 0).min(0).slider_max(15),
            ),
            blocks: g.add(list(
                ListOf::Block,
                "blocks",
                "Block to use for spawn proofing.",
                &["minecraft:torch", "minecraft:stone_button", "minecraft:stone_slab"],
            ).filter(crate::filters::spawn_proof)),
            mode: g.add(Mode::setting("mode", "Which spawn types should be spawn proofed.", Mode::Both)),
            rotate: g.add(boolean("rotate", "Rotates towards the blocks being placed.", true)),
            spawns: Vec::new(),
            timer: 0,
        }
    }

    fn find(&self, host: &dyn ClientHost) -> inv::Found {
        let blocks = self.blocks.get();
        inv::find_in_hotbar(host, &|s| s.and_then(|s| place::block_of(host, s)).is_some_and(|id| blocks.contains(&id)))
    }

    fn out_of_range(&self, host: &dyn ClientHost, pos: [i32; 3]) -> bool {
        let Some(p) = utils::player_entity(host).and_then(|me| me.position(host)) else { return true };
        let distance = utils::squared_distance(p, pos.map(|c| f64::from(c) + 0.5));
        let range = self.range.get();
        if distance > range * range {
            return true;
        }
        let walls = self.walls_range.get();
        interact::behind_blocks(host, pos) && distance > walls * walls
    }
}

impl Behaviour for SpawnProofer {
    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if self.timer < self.delay.get() {
            return;
        }
        if !self.find(host).found() {
            m.error(host, "Found none of the chosen blocks in hotbar.");
            m.queue_toggle();
            return;
        }
        let mut spawns = Vec::new();
        let reach = self.range.get().ceil() as i32;
        let limit = self.light_level.get();
        let mode = self.mode.get();
        utils::block_iterator(host, reach, reach, |pos, state| {
            let spawn = mob_spawn(host, pos, state, limit);
            let wanted = match spawn {
                MobSpawn::Always => mode != Mode::Potential,
                MobSpawn::Potential => mode != Mode::Always,
                MobSpawn::Never => false,
            };
            if wanted && place::can_place(host, pos, true) && !self.out_of_range(host, pos) {
                spawns.push(pos);
            }
        });
        self.spawns = spawns;
    }

    fn tick_post(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let waited = self.timer;
        self.timer = self.timer.saturating_add(1);
        if waited < self.delay.get() || self.spawns.is_empty() {
            return;
        }
        let block = self.find(host);
        if !block.found() {
            m.error(host, "Found none of the chosen blocks in hotbar.");
            m.queue_toggle();
            return;
        }
        let mut placed = 0;
        let lights = inv::stack(host, block.slot)
            .and_then(|s| host.item_block(s.item()))
            .and_then(|k| host.block_state_default(k))
            .and_then(|s| host.block_states().light_emission(s))
            .is_some_and(|l| l > 0);
        if lights {
            self.spawns.sort_by_key(|&p| raw_brightness(host, p));
            // one light source a tick, to stop unnecessary placements
            placed = self.per_tick.get() - 1;
        }
        for &pos in &self.spawns {
            if placed >= self.per_tick.get() {
                continue;
            }
            if place::place_at(host, pos, block, self.rotate.get().then_some(-50), true, false, true) {
                placed += 1;
            }
        }
        self.timer = 0;
    }
}
