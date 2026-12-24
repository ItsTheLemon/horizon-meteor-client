// What Xray and Wall Hack change in the chunk meshes: a support module compiled inside the game's
// `game::remote` module (horizon-mod.toml, [[native.module]] "meteor_terrain").
//
// The mesher sees nothing for a state in `terrain::HIDDEN` (its neighbours' faces show). The faces Xray
// shows although the neighbour covers them (`Xray.modifyDrawSide`) are added as section geometry.
use super::*;
use horizon_client::streaming::WorkerContext;
use horizon_core::geometry::Direction;
use horizon_core::position::BlockPos;
use mod_api::{ColorResolver, SectionGeometryContext, SectionQuad};
use mod_meteor_client::modules::render::{terrain, wall_hack, xray};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, PoisonError, RwLock};

/// What the chunks are meshed for; all default while no module asks for anything.
#[derive(Clone, Default, PartialEq)]
struct Asked {
    changes: u32,
    xray: bool,
    wall: bool,
    /// The resource pack's tables, for the states' models.
    tables: usize,
}

thread_local! {
    static ASKED: RefCell<Asked> = RefCell::new(Asked::default());
    /// By state id: the block entity is left out while the block is not exposed.
    static INSIDE: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
    static IDS: RefCell<Option<(usize, Arc<HashMap<mod_api::BlockState, u32>>)>> = const { RefCell::new(None) };
}

static DRAW: RwLock<Option<Arc<Draw>>> = RwLock::new(None);

/// Every frame, and before the client's tick.
pub fn sync(game: &mut Game<'_>) {
    let _ = terrain::FACES.set(faces);
    let live = game.player.is_some();
    terrain::SHADER_PACK.store(game.streaming.shader_pack, Relaxed);
    let (xray, wall) = (live && mod_meteor_client::modules::is_active("xray"), live && mod_meteor_client::modules::is_active("wall-hack"));
    let blocks = xray || wall;
    let asked = Asked {
        changes: if blocks { terrain::changes() } else { 0 },
        xray,
        wall,
        tables: if blocks { Arc::as_ptr(&game.pack.context.tables) as usize } else { 0 },
    };
    let before = ASKED.with_borrow(Clone::clone);
    if asked != before {
        blocks_changed(game, &asked);
        if before.xray && !asked.xray {
            game.streaming.smooth_lighting = game.settings.smooth_lighting;
        }
        ASKED.set(asked);
        // `levelExtractor.allChanged()`
        game.streaming.reload_sections(&mut game.world);
    }
    // `onAmbientOcclusion`: every block lets all light through
    if xray && game.streaming.smooth_lighting {
        game.streaming.smooth_lighting = false;
        game.streaming.reload_sections(&mut game.world);
    }
}

/// `Xray.onRenderBlockEntity`
pub fn entity_hidden(game: &Game<'_>, at: [i32; 3], state: u32) -> bool {
    INSIDE.with_borrow(|s| s.get(state as usize) == Some(&true)) && !exposed_in_game(game, at)
}

/// `BlockUtils.isExposed`
fn exposed_in_game(game: &Game<'_>, at: [i32; 3]) -> bool {
    let draw = DRAW.read().unwrap_or_else(PoisonError::into_inner).clone();
    let Some(draw) = draw else { return true };
    Direction::ALL.iter().any(|d| {
        let [x, y, z] = beside(at, *d);
        !draw.solid(game.world.block(x, y, z).0)
    })
}

fn beside(at: [i32; 3], d: Direction) -> [i32; 3] {
    let n = d.normal();
    [at[0] + n[0], at[1] + n[1], at[2] + n[2]]
}

/// What the workers need for the faces Xray adds.
struct Draw {
    context: Arc<WorkerContext>,
    names: Arc<HashMap<u32, String>>,
    ids: Arc<HashMap<mod_api::BlockState, u32>>,
    /// The states whose faces are added.
    shown: HashMap<mod_api::BlockState, u32>,
    /// By state id: not on Xray's list, and nothing to the mesher.
    unlisted: Vec<bool>,
    hidden: Vec<bool>,
    exposed_only: bool,
}

impl Draw {
    /// `isSolidRender`
    fn solid(&self, id: u32) -> bool {
        self.context.tables.facts(BlockStateId(id)).is_some_and(|f| f.solid_render)
    }
}

/// `Xray.getAlpha` and `getFluidAlpha` for every state. The game's terrain has no see-through blocks of
/// a mod's making: anything below full opacity is left out.
fn blocks_changed(game: &mut Game<'_>, asked: &Asked) {
    let xray = xray::want().filter(|x| asked.xray && x.opacity < 255);
    let wall = wall_hack::want().filter(|w| asked.wall && w.opacity < 255);
    let registry = game.pack.assets.registry;
    let count = registry.len();
    let (mut inside_only, mut hidden, mut unlisted) = (vec![false; count], vec![false; count], vec![false; count]);
    let mut shown = HashSet::new();
    let list = |l: &[String]| l.iter().cloned().collect::<HashSet<String>>();
    let whitelist = xray.as_ref().map(|x| list(&x.blocks)).unwrap_or_default();
    let walls = wall.as_ref().map(|w| list(&w.blocks)).unwrap_or_default();
    let exposed_only = xray.as_ref().is_some_and(|x| x.exposed_only);
    for id in 0..count {
        let Some(state) = registry.state(BlockStateId(id as u32)) else { continue };
        let name = state.name.as_str();
        if matches!(name, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air") {
            continue;
        }
        let only_fluid = matches!(name, "minecraft:water" | "minecraft:lava" | "minecraft:bubble_column");
        let listed = whitelist.contains(name);
        unlisted[id] = !listed;
        if only_fluid {
            let fluid = if name == "minecraft:lava" { "minecraft:lava" } else { "minecraft:water" };
            hidden[id] = walls.contains(fluid)
                || !whitelist.contains(fluid) && xray.as_ref().is_some_and(|x| if fluid == "minecraft:lava" { x.lava } else { x.water });
            continue;
        }
        if walls.contains(name) {
            hidden[id] = true;
        } else if xray.is_some() {
            if listed {
                shown.insert(id as u32);
                // drawn back where it is exposed; a chest and the like have no model to take away
                if exposed_only {
                    let entity = game.res.block_entity_render().renders(id as u32);
                    inside_only[id] = entity;
                    hidden[id] = !entity;
                }
            } else {
                hidden[id] = true;
            }
        }
    }
    let ids = ids(game);
    INSIDE.set(inside_only);
    let names: Vec<_> = ids.iter().filter(|(_, id)| hidden[**id as usize]).map(|(s, _)| *s).collect();
    if let Ok(mut set) = terrain::HIDDEN.write() {
        *set = names.into_iter().collect();
    }
    game.refresh_render_visibility();
    let draw = xray.is_some().then(|| {
        Arc::new(Draw {
            context: game.pack.context.clone(),
            names: game.pack.layer_names.clone(),
            shown: ids.iter().filter(|(_, id)| shown.contains(id)).map(|(s, id)| (*s, *id)).collect(),
            ids,
            unlisted,
            hidden,
            exposed_only,
        })
    });
    *DRAW.write().unwrap_or_else(PoisonError::into_inner) = draw;
}

/// The mod API's name of every state.
fn ids(game: &Game<'_>) -> Arc<HashMap<mod_api::BlockState, u32>> {
    let tables = Arc::as_ptr(&game.pack.context.tables) as usize;
    IDS.with_borrow_mut(|cached| match cached {
        Some((of, ids)) if *of == tables => ids.clone(),
        _ => {
            let ids = (0..game.pack.assets.registry.len() as u32)
                .filter_map(|id| Some((BlockStateId(id).try_into_api().ok()?, id)))
                .collect();
            cached.insert((tables, Arc::new(ids))).1.clone()
        }
    })
}

/// The faces of listed blocks the mesher leaves out: toward a block that Xray hides or fades
/// (`modifyDrawSide`), and with `exposed-only` the whole of the exposed ones.
fn faces(origin: [i32; 3], context: &mut dyn SectionGeometryContext) {
    let draw = DRAW.read().unwrap_or_else(PoisonError::into_inner).clone();
    let Some(d) = draw.filter(|d| !d.shown.is_empty()) else { return };
    let (tables, catalog) = (&d.context.tables, &d.context.render.model_catalog);
    let mut visibility = tables.visibility.clone();
    let mut quads: Vec<(u32, SectionQuad)> = Vec::new();
    let mut slots = Vec::new();
    {
        let level = context.level();
        let id_at = |p: [i32; 3]| d.ids.get(&level.block_state(p)).copied().unwrap_or(0);
        let exposed = |p: [i32; 3]| Direction::ALL.iter().any(|&f| !d.solid(id_at(beside(p, f))));
        for i in 0..4096 {
            let local = [i & 15, i >> 8, i >> 4 & 15];
            let p = [origin[0] + local[0], origin[1] + local[1], origin[2] + local[2]];
            let Some(&id) = d.shown.get(&level.block_state(p)) else { continue };
            if d.exposed_only && !exposed(p) {
                continue;
            }
            let state = BlockStateId(id);
            let name = d.context.assets.registry.state(state).map_or("", |s| s.name.as_str());
            // which sides are to be drawn here
            let sides = Direction::ALL.map(|f| {
                let at = beside(p, f);
                let n = id_at(at);
                let seen = n == 0
                    || d.hidden.get(n as usize) == Some(&true)
                    || visibility.should_render_face(state, BlockStateId(n), f, true).unwrap_or(true);
                if seen {
                    return d.exposed_only;
                }
                let blocked = d.unlisted.get(n as usize) == Some(&true) || d.exposed_only && !exposed(at);
                let solid = d.solid(n);
                let covered = tables.visibility.occlusion_face(BlockStateId(n), f.opposite()).is_some_and(|(face, _)| face == 1);
                let same = d.context.assets.registry.state(BlockStateId(n)).is_some_and(|s| s.name == name);
                // between two blocks that both stay opaque nobody sees it
                (blocked || !solid) && !(covered && same && solid && !blocked)
            });
            if !d.exposed_only && !sides.contains(&true) {
                continue;
            }
            if catalog.model_slots_at(state, BlockPos::new(p[0], p[1], p[2]), &mut slots).is_err() {
                continue;
            }
            let offset = tables.offset(state, p[0], p[2]).unwrap_or([0.0; 3]);
            for face in slots.iter().filter_map(|s| catalog.model_by_slot(*s)).flat_map(|m| &m.faces) {
                let q = &face.quad;
                if !q.cull.map_or(d.exposed_only, |side| sides[side as usize]) {
                    continue;
                }
                let positions = q.positions.map(|v| std::array::from_fn(|k| local[k] as f32 + v[k] + offset[k] as f32));
                // a section takes nothing beyond its own bounds
                if positions.iter().flatten().any(|c: &f32| !(0.0..=16.0).contains(c)) {
                    continue;
                }
                let toward = q.shade_direction_override.unwrap_or(q.facing) as usize;
                let shade = if q.shade { level.shade(SIDES[toward]) } else { 1.0 };
                let tint = if q.tint_index < 0 { 0xFF_FFFF } else { tint(tables, level, state, name, q.tint_index, p) };
                let channel = |shift: u32| (((tint >> shift & 255) as f32 * shade) as u32).min(255) << shift;
                quads.push((
                    face.layer,
                    SectionQuad {
                        positions,
                        uvs: q.uv.map(|uv| uv.map(|c| c.clamp(0.0, 1.0))),
                        color: 0xFF00_0000 | channel(16) | channel(8) | channel(0),
                        light: [15, 15],
                        translucent: face.translucent,
                    },
                ));
            }
        }
    }
    for (layer, quad) in quads {
        let Some(name) = d.names.get(&layer) else { continue };
        let named = if name.contains(':') { name.clone() } else { format!("minecraft:{name}") };
        if !context.add(&named, quad) {
            return;
        }
    }
}

const SIDES: [mod_api::Direction; 6] = [
    mod_api::Direction::Down,
    mod_api::Direction::Up,
    mod_api::Direction::North,
    mod_api::Direction::South,
    mod_api::Direction::West,
    mod_api::Direction::East,
];

/// The block's colour as `BlockColors` gives it, by the biome where it has one.
fn tint(
    tables: &horizon_client::mesher::MeshTables,
    level: &dyn mod_api::BlockAndTintGetter,
    state: BlockStateId,
    name: &str,
    index: i32,
    at: [i32; 3],
) -> u32 {
    let resolver = match name.strip_prefix("minecraft:").unwrap_or(name) {
        "grass_block" | "short_grass" | "tall_grass" | "fern" | "large_fern" | "potted_fern" | "bush" | "sugar_cane" => ColorResolver::Grass,
        "oak_leaves" | "jungle_leaves" | "acacia_leaves" | "dark_oak_leaves" | "mangrove_leaves" | "vine" => ColorResolver::Foliage,
        "leaf_litter" => ColorResolver::DryFoliage,
        "water_cauldron" => ColorResolver::Water,
        _ => return tables.default_tint(state, index, 0xFF_FFFF).unwrap_or(0xFF_FFFF) & 0xFF_FFFF,
    };
    level.block_tint(at, resolver) & 0xFF_FFFF
}
