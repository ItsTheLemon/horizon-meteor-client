// ESP's Shader and Wireframe modes and StorageESP's Shader mode where the game builds its entities
// (horizon-mod.toml, [[native.module]] "meteor_esp"): around `joined_geometry` by `mixin/render/no_entities.rs`
// (`native/chams.rs`), and in `Game::mark_outline` by `mixin/render/esp_outline.rs`.
use crate::game::Game;
use horizon_client_render::block_entity_render::{AnimKind, Scene};
use horizon_client_render::render_geometry::Vertex;
use mod_meteor_client::modules::render::{esp, storage_esp};
use std::cell::RefCell;

thread_local! {
    /// The camera of the entities being built.
    static CAMERA: std::cell::Cell<[f64; 3]> = const { std::cell::Cell::new([0.0; 3]) };
    /// Where the items and blocks are in the atlas, and the atlas it was read from.
    static FLAT: RefCell<(u64, Vec<([f32; 4], bool)>)> = const { RefCell::new((u64::MAX, Vec::new())) };
}

fn point(v: &Vertex, color: u32) -> esp::Point {
    let f = f32::to_bits;
    [f(v.pos[0]), f(v.pos[1]), f(v.pos[2]), f(v.uv[0]), f(v.uv[1]), v.layer, color]
}

pub fn before(game: &Game<'_>, camera: glam::DVec3) {
    use mod_meteor_client::modules::render::nametags;
    if nametags::wanted() {
        let carts = game.carts.iter().map(|c| (c.id, i32::from(c.fuse)));
        let names = game.remote_player_names_body().into_iter().filter_map(|(_, name)| {
            let team = game.score.board.players_team(&name)?;
            let shown = team.formatted_name(horizon_client::text::Text::literal(name.clone())).plain();
            Some((name.to_string(), shown))
        });
        nametags::copied(game.tnts.iter().map(|t| (t.id, i32::from(t.fuse))).chain(carts), names);
    }
    crate::game::remote::meteor_outline::start();
    CAMERA.set(camera.to_array());
    esp::begin_frame();
}

/// `mark_outline` with one of ESP's keys: the vertices are ESP's, and the game's only if the entity glows by
/// itself.
pub fn mark(game: &Game<'_>, vertices: &[Vertex], rgb: u32) -> bool {
    let Some(key) = esp::key(rgb) else { return false };
    let color = horizon_client::mobs::render::abgr(key.rgb);
    let glint = |q: &[Vertex]| q[0].layer & 0xffff == horizon_client::mobs::render::ARMOR_GLINT_ONLY;
    let quads = vertices.chunks_exact(4).filter(|q| !glint(q));
    let points = quads.flat_map(|q| q.iter().map(|v| point(v, color)));
    FLAT.with_borrow_mut(|(revision, sprites)| {
        if *revision != game.gui.atlas.revision {
            *revision = game.gui.atlas.revision;
            let flat = |n: &str| n.starts_with("item/") || n.starts_with("block/");
            sprites.clear();
            sprites.extend(game.gui.atlas.sprites.iter().map(|(n, r)| ([r.u0, r.v0, r.u1, r.v1], flat(n))));
        }
        let last = std::cell::Cell::new(([2.0_f32, 2.0, 2.0, 2.0], false));
        let model = |q: &[esp::Point]| {
            // a texture of its own is a skin's
            if matches!(q[0][5] & 0xffff, 49 | 50) {
                return true;
            }
            let mid = |i: usize| (f32::from_bits(q[0][i]) + f32::from_bits(q[2][i])) / 2.0;
            let at = [mid(3), mid(4)];
            let inside = |r: &[f32; 4]| at[0] >= r[0] && at[0] <= r[2] && at[1] >= r[1] && at[1] <= r[3];
            if !inside(&last.get().0) {
                last.set(sprites.iter().find(|(r, _)| inside(r)).copied().unwrap_or(([2.0; 4], false)));
            }
            !last.get().1
        };
        esp::collect(key, CAMERA.get(), points, model);
    });
    if let Some(vanilla) = key.vanilla {
        game.mark_outline(vertices, vanilla);
    }
    true
}

/// The entities the game draws without ever asking for their outline (boats, minecarts, armour stands,
/// item frames, crystals ...). The frame's entities are in `out` from `start` on.
pub fn after(game: &Game<'_>, camera: glam::DVec3, start: usize, out: &[Vertex]) {
    if esp::force_render() {
        let runs = game.entity_motion.borrow().clone();
        let mut colors: std::collections::HashMap<u32, Option<u32>> = Default::default();
        for (i, &(first, tag)) in runs.iter().enumerate() {
            let first = first as usize;
            let end = runs.get(i + 1).map_or(out.len(), |r| r.0 as usize).min(out.len());
            if first < start || first >= end || !matches!(tag >> 32, 3 | 4) {
                continue;
            }
            let id = tag as u32;
            let color = match colors.get(&id) {
                Some(c) => *c,
                None => {
                    let c = if esp::asked(id) { None } else { game.entity_outline(id, "", None) };
                    colors.insert(id, c);
                    c
                }
            };
            if let Some(rgb) = color {
                game.mark_outline(&out[first..end], rgb);
            }
        }
    }
    storage(game, camera);
}

/// `SimpleBlockRenderer.renderWithBlockEntity` of StorageESP's blocks: block model and block entity model,
/// positions only.
fn storage(game: &Game<'_>, camera: glam::DVec3) {
    let (blocks, mut outline) = storage_esp::take_models();
    let mut slot = esp::STORAGE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    *slot = None;
    if blocks.is_empty() {
        return;
    }
    let alpha = game.clock.fraction() as f32;
    let anim = |p: [i32; 3], kind: AnimKind| game.block_anim_for(p, kind, alpha);
    let scene = Scene {
        camera,
        spyglass_outline: false,
        orientation: game.camera_orientation(),
        anim: &anim,
        texts: None,
        partial: alpha,
        game_time: game.world.game_time,
        max_y: game.world.shape.max_y() - 1,
        world: &game.world,
        sprites: &game.gui.atlas.sprites,
        emissive: &game.gui.atlas.emissive,
        translucent_sprites: &game.gui.atlas.translucent,
        atlas_revision: game.gui.atlas.revision,
        nether: game.nether_lighting(),
        lid: &|p: [i32; 3]| game.chest_lid(p, alpha),
        sign: &|_| None,
        sign_revision: None,
        banner: &|_, _| {},
        skull: &|_| None,
        glyph: &|c| game.gui.atlas.glyph_cell(c),
        glyphs: (game.gui.atlas.font.epoch(), horizon_client::lang::generation()),
        simple_from: 0,
        font: Some(&game.gui.atlas.font),
        dynamic_visible: None,
    };
    let mut quads = Vec::new();
    for (pos, color) in blocks {
        let state = game.world.block(pos[0], pos[1], pos[2]);
        quads.clear();
        let at = horizon_core::position::BlockPos::new(pos[0], pos[1], pos[2]);
        let origin = glam::DVec3::new(f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2])) - camera;
        game.falling_model_vertices(state, at, origin.as_vec3(), 0, &mut quads);
        game.res.block_entity_render().render(&scene, std::iter::once(&(pos, state.0)), &mut quads);
        outline.points.extend(quads.iter().map(|v| {
            let mut p = point(v, color);
            p[5] = esp::PLAIN;
            p
        }));
    }
    *slot = Some(outline);
}
