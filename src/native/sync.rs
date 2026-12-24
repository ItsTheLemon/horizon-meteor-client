// Settings the game's own state has to follow, looked at every frame and before each client tick: a
// support module compiled inside the game's `game::remote` module (horizon-mod.toml,
// [[native.module]] "meteor_sync").
use super::*;
use horizon_client::environment::Sky;
use horizon_core::geometry::Aabb;
use horizon_client::pack_hooks::Lightmaps;
use mod_meteor_client::modules::player::name_protect;
use mod_meteor_client::modules::render::fullbright;
use mod_meteor_client::modules::world::collisions;
use mod_meteor_client::systems::proxies;
use std::cell::{Cell, RefCell};
use std::sync::Arc;

pub fn sync(game: &mut Game<'_>) {
    proxies::sync();
    name_protect::sync();
    light(game);
    super::meteor_terrain::sync(game);
    mod_meteor_client::modules::render::trajectories::set_border(game.border.geometry().bounds(0.0));
    crate::game::books::meteor_books::open_wanted(game);
}

// ---------------------------------------------------------------- Fullbright's Luminance

/// The light table with no level below the module's.
struct Least {
    sky: usize,
    block: usize,
    /// The resource pack's own table.
    pack: Option<Arc<dyn Lightmaps>>,
}

impl Lightmaps for Least {
    fn columns(&self, sky: &Sky, flicker: f32, night_vision: bool) -> Option<[[f32; 3]; 32]> {
        let mut rows = self
            .pack
            .as_ref()
            .and_then(|p| p.columns(sky, flicker, night_vision))
            .unwrap_or_else(|| vanilla(sky, flicker, night_vision));
        for level in 0..self.sky {
            rows[level] = rows[self.sky];
        }
        for level in 0..self.block {
            rows[16 + level] = rows[16 + self.block];
        }
        Some(rows)
    }
}

/// `lightmap.fsh`: the light of the sky's levels, then of the blocks'.
fn vanilla(sky: &Sky, flicker: f32, night_vision: bool) -> [[f32; 3]; 32] {
    let brightness = |level: usize| {
        let level = level as f32 / 15.0;
        level / (4.0 - 3.0 * level)
    };
    std::array::from_fn(|row| {
        let level = row & 15;
        std::array::from_fn(|c| {
            255.0
                * if row < 16 {
                    let ambient = sky.ambient_light_color[c].max(if night_vision { 0.6 } else { 0.0 });
                    ambient + sky.sky_light_color[c] * brightness(level) * sky.sky_light_factor
                } else {
                    let parabolic = 0.9 * (2.0 * level as f32 / 15.0 - 1.0).powi(2);
                    let tint = sky.block_light_tint[c];
                    (tint + (1.0 - tint) * parabolic) * brightness(level) * (1.4 + flicker)
                }
        })
    })
}

fn light(game: &mut Game<'_>) {
    thread_local!(static SET: Cell<([u32; 2], usize, usize)> = const { Cell::new(([0, 0], 0, 0)) });
    let least = if game.player.is_some() { fullbright::luminance() } else { [0, 0] };
    let render = Arc::as_ptr(&game.pack.render) as usize;
    let Some(renderer) = game.renderer.as_mut() else { return };
    let wanted = if least == [0, 0] { (least, 0, 0) } else { (least, render, &*renderer as *const _ as usize) };
    if SET.replace(wanted) == wanted {
        return;
    }
    let pack = game.pack.render.lightmaps.clone();
    renderer.set_light_palettes(if least == [0, 0] {
        pack
    } else {
        Some(Arc::new(Least { sky: least[0] as usize, block: least[1] as usize, pack }))
    });
}

// ---------------------------------------------------------------- Collisions

/// Block states by number, for the player's collisions.
struct Boxes {
    names: Vec<String>,
    tables: usize,
    full: Vec<bool>,
    air: Vec<bool>,
    magma: Option<u32>,
}
thread_local! {
    static BOXES: RefCell<Option<Boxes>> = const { RefCell::new(None) };
}

/// `CollisionShapeEvent`: the full boxes round the player of the listed blocks and of the air over magma.
pub fn collision_boxes(game: &Game<'_>, out: &mut Vec<Aabb>) {
    let Some(wanted) = collisions::shapes().filter(|w| w.magma || !w.blocks.is_empty()) else { return };
    let Some(player) = game.player.as_ref() else { return };
    let registry = &game.pack.assets.registry;
    let tables = Arc::as_ptr(&game.pack.context.tables) as usize;
    BOXES.with_borrow_mut(|boxes| {
        if boxes.as_ref().is_none_or(|b| b.names != wanted.blocks || b.tables != tables) {
            let states = || (0..registry.len() as u32).map(|id| registry.state(BlockStateId(id)));
            let full = states()
                .map(|s| s.is_some_and(|s| wanted.blocks.contains(&s.name) && s.properties.get("waterlogged").is_none_or(|v| v != "true")))
                .collect();
            let air = states()
                .map(|s| s.is_some_and(|s| matches!(s.name.as_str(), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")))
                .collect();
            let magma = registry.default_state("minecraft:magma_block").map(|s| s.0);
            *boxes = Some(Boxes { names: wanted.blocks, tables, full, air, magma });
        }
        let Some(b) = boxes.as_ref() else { return };
        let over_magma = wanted.magma && !player.shift_key_down;
        let bounds = player.bounds();
        let (lo, hi) = (bounds.min_position(), bounds.max_position());
        // as far as one tick's move and a step reach
        let v = player.velocity;
        let reach = |v: f64| v.abs().min(8.0) + 1.5;
        let range = |lo: f64, hi: f64, v: f64| ((lo - reach(v)).floor() as i32)..=((hi + reach(v)).floor() as i32);
        for y in range(lo.y, hi.y, v.y) {
            for z in range(lo.z, hi.z, v.z) {
                for x in range(lo.x, hi.x, v.x) {
                    let state = game.world.block(x, y, z).0;
                    let solid = b.full.get(state as usize) == Some(&true)
                        || over_magma && b.air.get(state as usize) == Some(&true) && Some(game.world.block(x, y - 1, z).0) == b.magma;
                    if solid {
                        let at = Vec3::new(x.into(), y.into(), z.into());
                        out.push(Aabb::new(at, Vec3::new(at.x + 1.0, at.y + 1.0, at.z + 1.0)));
                    }
                }
            }
        }
    });
}

// ---------------------------------------------------------------- ServerSpoof

/// A `BrandPayload` with the brand the module gives, after the game's own "vanilla".
pub fn send_brand(game: *mut (), brand: &str) {
    let game = unsafe { &mut *(game as *mut Game<'_>) };
    let Some(r) = game.remote.as_ref() else { return };
    let mut w = horizon_protocol::buf::Writer::new();
    w.string(brand);
    r.session.send(S::CustomPayload(horizon_protocol::packets::custom_payload::CustomPayload { channel: "minecraft:brand".to_owned(), data: w.data }));
}
