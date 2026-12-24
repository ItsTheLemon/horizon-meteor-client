// Chams and PopChams where the game builds its entities (horizon-mod.toml, [[native.module]]
// "meteor_chams"): called around `joined_geometry` by `mixin/render/no_entities.rs`, and by the arm's and
// the crystals' mixins.
use crate::game::Game;
use horizon_client::mobs::Mob;
use horizon_client_render::render_geometry::Vertex;
use mod_meteor_client::modules::render::chams::{self, Paint};
use mod_meteor_client::modules::render::pop_chams;

const PLAYER: &str = "minecraft:player";
/// The overlay of a quad that samples a texture of its own, opaque and blended.
const OPAQUE: u32 = horizon_client::gfx::DYNAMIC_OPAQUE_OVERLAY;
const TRANSLUCENT: u32 = horizon_client::gfx::DYNAMIC_TRANSLUCENT_OVERLAY;
/// `horizon_client_render::gfx::OIT_ENTITY`: the render type has a stage of its own in improved transparency.
const OIT: u32 = 1 << 24;

type Rect = [f32; 4];

fn sprite(game: &Game<'_>, name: &str) -> Option<Rect> {
    game.gui.atlas.sprites.get(name).map(|r| [r.u0, r.v0, r.u1, r.v1])
}

fn inside(uv: [f32; 2], r: Rect) -> bool {
    uv[0] >= r[0] && uv[0] <= r[2] && uv[1] >= r[1] && uv[1] <= r[3]
}

/// What `before` changed, to put back.
pub struct Scaled {
    others: Vec<(u32, f32)>,
    own: Option<f32>,
}

/// Chams' players `scale`: the scale the renderer reads, only for the drawing.
pub fn before(game: &mut Game<'_>) -> Scaled {
    let fire = ["block/fire_0", "block/fire_1"].into_iter().filter_map(|n| sprite(game, n)).collect();
    chams::begin_frame(fire);
    scale(game)
}

pub fn scale(game: &mut Game<'_>) -> Scaled {
    let mut scaled = Scaled { others: Vec::new(), own: None };
    let grow = |m: &mut Mob, scale: f32| {
        let old = m.extra.model_scale;
        // a scale of 0 means none was set
        m.extra.model_scale = (m.model_scale() * scale).max(1.0e-6);
        old
    };
    if let Some(scale) = chams::player_scale(false) {
        for m in game.mobs.iter_mut().filter(|m| &*m.kind.id == PLAYER) {
            let id = m.id;
            scaled.others.push((id, grow(m, scale)));
        }
    }
    if let Some(scale) = chams::player_scale(true)
        && let Some(m) = game.player_model.as_mut()
    {
        scaled.own = Some(grow(m, scale));
    }
    scaled
}

pub fn unscale(game: &mut Game<'_>, scaled: Scaled) {
    if !scaled.others.is_empty() {
        for m in game.mobs.iter_mut() {
            if let Some((_, old)) = scaled.others.iter().find(|(id, _)| *id == m.id) {
                m.extra.model_scale = *old;
            }
        }
    }
    if let (Some(old), Some(m)) = (scaled.own, game.player_model.as_mut()) {
        m.extra.model_scale = old;
    }
}

/// The frame's entities are in `out` from `start` on.
pub fn after(game: &mut Game<'_>, camera: glam::DVec3, scaled: Scaled, start: usize, out: &mut [Vertex]) {
    unscale(game, scaled);
    for popped in pop_chams::take_popped() {
        if let Some((player, feet, faces)) = ghost(game, popped.id) {
            pop_chams::add(popped, player, feet, faces);
        }
    }
    paint_players(game, start, out);
    paint_crystals(game, camera, start, out);
}

/// Every player's body in Chams' colour. The runs are in the order they were drawn: `mark_motion`.
fn paint_players(game: &Game<'_>, start: usize, out: &mut [Vertex]) {
    if chams::player_paint(Some(0)).is_none() && chams::player_paint(None).is_none() {
        return;
    }
    let runs = game.entity_motion.borrow();
    for (i, &(first, tag)) in runs.iter().enumerate() {
        let first = first as usize;
        let end = runs.get(i + 1).map_or(out.len(), |r| r.0 as usize).min(out.len());
        if first < start || first >= end {
            continue;
        }
        let (mob, paint) = if tag == Game::MOTION_OWN_PLAYER {
            (game.player_model.as_ref(), chams::player_paint(None))
        } else if tag >> 32 == 1 {
            let id = tag as u32;
            (game.mobs.iter().find(|m| m.id == id && &*m.kind.id == PLAYER), chams::player_paint(Some(id)))
        } else {
            continue;
        };
        if let (Some(mob), Some(paint)) = (mob, paint) {
            paint_body(game, mob, paint, &mut out[first..end]);
        }
    }
}

/// The quads that show the player's skin: the body and its outer layer. Armour, held items and the cape
/// have textures of their own and keep their colours.
fn paint_body(game: &Game<'_>, mob: &Mob, paint: Paint, quads: &mut [Vertex]) {
    let own_texture = mob.skin.as_deref().and_then(|s| game.dynamic_textures.lookup(s)).map(|(handle, _)| handle);
    let skin = match own_texture {
        Some(_) => None,
        None => mob.skin.as_deref().and_then(|s| sprite(game, s)).or_else(|| {
            // no skin of its own: one of the default players, whichever the first quad shows
            let q = quads.first_chunk::<4>()?;
            let middle = [(q[0].uv[0] + q[2].uv[0]) / 2.0, (q[0].uv[1] + q[2].uv[1]) / 2.0];
            let sprites = game.gui.atlas.sprites.iter();
            let mut players = sprites.filter(|(name, _)| name.starts_with("entity/player/"));
            players.map(|(_, r)| [r.u0, r.v0, r.u1, r.v1]).find(|r| inside(middle, *r))
        }),
    };
    let handle = own_texture.map(|h| horizon_client::gfx::encode_dynamic_texture_handle(h)[0].to_bits());
    let white = sprite(game, "horizon/white");
    for quad in quads.chunks_exact_mut(4) {
        let body = match (handle, skin) {
            (Some(h), _) => {
                matches!(quad[0].layer & 0xffff, OPAQUE | TRANSLUCENT) && quad[0].glint_uv[0].to_bits() == h
            }
            (None, Some(r)) => {
                !matches!(quad[0].layer & 0xffff, OPAQUE | TRANSLUCENT) && quad.iter().all(|v| inside(v.uv, r))
            }
            (None, None) => false,
        };
        if body {
            repaint(quad, paint, white);
        }
    }
}

/// `submitModel` with a tint, in `entityTranslucent` or, without the texture, over `blank.png`.
fn repaint(quads: &mut [Vertex], paint: Paint, white: Option<Rect>) {
    for v in quads {
        v.color = paint.color;
        let own_texture = matches!(v.layer & 0xffff, OPAQUE | TRANSLUCENT);
        if let (false, Some(w)) = (paint.texture, white) {
            v.uv = [(w[0] + w[2]) / 2.0, (w[1] + w[3]) / 2.0];
            if own_texture {
                v.layer &= !0xffff;
                v.glint_uv = [0.0; 2];
            }
            v.layer |= OIT;
        } else if own_texture {
            v.layer = (v.layer & !0xffff) | TRANSLUCENT;
        } else {
            v.layer |= OIT;
        }
    }
}

thread_local! {
    static ARM: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The first-person arm's own vertices begin here.
pub fn arm_start(at: usize) {
    ARM.set(at);
}

/// `renderHand`: the first-person arm.
pub fn paint_arm(game: &Game<'_>, out: &mut [Vertex]) {
    let start = ARM.get();
    if let Some(paint) = chams::hand_paint()
        && start < out.len()
    {
        repaint(&mut out[start..], paint, sprite(game, "horizon/white"));
    }
}

/// The end crystals and their beams once more, in the places the game has just drawn them to: the
/// same quads in the same order, with Chams' bounce, turning, size, texture and colour.
fn paint_crystals(game: &Game<'_>, camera: glam::DVec3, start: usize, out: &mut [Vertex]) {
    use horizon_client::end_crystal;
    let Some(c) = chams::crystal() else { return };
    let sprite = game.gui.atlas.sprites.get("entity/end_crystal/end_crystal").copied();
    let (Some(model), Some(r)) = (game.crystal_model.as_ref(), sprite) else { return };
    let runs = game.entity_motion.borrow().clone();
    let partial = game.clock.fraction() as f32;
    let mut drawn = Vec::new();
    let len = out.len();
    let end = |i: usize| runs.get(i + 1).map_or(len, |r| r.0 as usize).min(len);
    for (i, &(first, tag)) in runs.iter().enumerate() {
        let (first, last) = (first as usize, end(i));
        if first < start || first >= last || tag >> 32 != 3 {
            continue;
        }
        let Some(crystal) = game.crystals.iter().find(|c| c.id == tag as u32) else { continue };
        let feet = glam::DVec3::new(crystal.position.x, crystal.position.y, crystal.position.z);
        let age = crystal.time as f32 + partial;
        let light = game.world.light(feet.x.floor() as i32, feet.y.floor() as i32, feet.z.floor() as i32);
        let packed = (u32::from(light >> 4) * 16) | ((u32::from(light & 15) * 16) << 8);
        let mut poses = end_crystal::poses(model, age, crystal.show_bottom);
        crystal_poses(&mut poses, age);
        let rel = feet - camera;
        let base = glam::Mat4::from_translation(rel.as_vec3())
            * glam::Mat4::from_scale(glam::Vec3::splat(2.0))
            * glam::Mat4::from_translation(glam::Vec3::new(0.0, -0.5, 0.0));
        let Some((base, uv, color)) = crystal_model(rel, base, [r.u0, r.v0, r.u1, r.v1], white(game)) else { return };
        drawn.clear();
        horizon_client::mobs::render::draw(model, base, &poses, uv, color, packed, 0, &mut drawn);
        for v in &mut drawn {
            v.layer |= u32::from(horizon_client::mesher::BRIGHT) << 16;
        }
        blended(&mut drawn);
        if drawn.len() == last - first {
            out[first..last].copy_from_slice(&drawn);
        }
        // the beam is the run right after its crystal
        let Some(target) = crystal.beam else { continue };
        let beam = last..end(i + 1);
        if runs.get(i + 1).is_none_or(|r| r.1 != 0) {
            continue;
        }
        let from = glam::DVec3::new(f64::from(target[0]) + 0.5, f64::from(target[1]) + 0.5, f64::from(target[2]) + 0.5);
        let delta = feet - from + glam::DVec3::new(0.0, f64::from(chams::crystal_y(age, c.bounce)), 0.0);
        // drawing it marks a run of its own, which is not one of the frame's
        let spans = game.entity_spans.borrow().clone();
        drawn.clear();
        game.crystal_beam(from, delta, age, camera, &mut drawn);
        *game.entity_motion.borrow_mut() = runs.clone();
        *game.entity_spans.borrow_mut() = spans;
        if beam.len() >= drawn.len() {
            out[beam.start..beam.start + drawn.len()].copy_from_slice(&drawn);
        }
    }
}

/// `EndCrystalModel.setupAnim` with Chams' bounce and speed, over the game's own pose.
fn crystal_poses(poses: &mut horizon_client::mobs::anim::Poses, age: f32) {
    let Some(c) = chams::crystal() else { return };
    poses.get("outer_glass")[1] += (chams::crystal_y(age, c.bounce) - chams::crystal_y(age, 1.0)) * 16.0 / 2.0;
    let speed = age * c.rotation_speed * 3.0;
    let sin45 = std::f32::consts::FRAC_PI_4.sin();
    let tilt = glam::Quat::from_axis_angle(glam::Vec3::new(sin45, 0.0, sin45), std::f32::consts::FRAC_PI_3);
    let spin = glam::Quat::from_rotation_y(speed.to_radians());
    for (part, rotation) in [("outer_glass", spin * tilt), ("inner_glass", tilt * spin), ("cube", tilt * spin)] {
        let (z, y, x) = rotation.to_euler(glam::EulerRot::ZYX);
        poses.get(part)[3..6].copy_from_slice(&[x, y, z]);
    }
}

/// How the crystal's model is drawn: its matrix (scaled about the entity), its texture and its colour.
fn crystal_model(
    rel: glam::DVec3,
    base: glam::Mat4,
    uv: Rect,
    white: Option<Rect>,
) -> Option<(glam::Mat4, Rect, u32)> {
    let c = chams::crystal()?;
    let at = rel.as_vec3();
    let base = glam::Mat4::from_translation(at)
        * glam::Mat4::from_scale(glam::Vec3::splat(c.scale))
        * glam::Mat4::from_translation(-at)
        * base;
    let uv = match white {
        Some(w) if !c.paint.texture => {
            let middle = [(w[0] + w[2]) / 2.0, (w[1] + w[3]) / 2.0];
            [middle[0], middle[1], middle[0], middle[1]]
        }
        _ => uv,
    };
    Some((base, uv, c.paint.color))
}

pub fn white(game: &Game<'_>) -> Option<Rect> {
    sprite(game, "horizon/white")
}

pub fn blended(quads: &mut [Vertex]) {
    for v in quads {
        v.layer |= OIT;
    }
}

/// PopChams' `FakePlayerEntity`: what the player's renderer submits as models (no held items, no name).
fn ghost(game: &Game<'_>, id: u32) -> Option<(u128, [f64; 3], Vec<pop_chams::Face>)> {
    let mob = game.mobs.iter().find(|m| m.id == id && &*m.kind.id == PLAYER)?;
    let feet = glam::DVec3::new(mob.position.x, mob.position.y, mob.position.z);
    let atlas = &game.gui.atlas;
    let lookup = |name: &str| atlas.sprites.get(name).map(|r| [r.u0, r.v0, r.u1, r.v1]);
    let armor = game.worn_armor_layers(mob);
    let worn = game.mob_armor_layers(mob);
    let mut out = Vec::new();
    horizon_client::mobs::render::render_with_hidden(
        mob,
        1.0,
        feet,
        &lookup,
        0,
        game.res.mob_data(),
        &worn,
        &armor,
        Default::default(),
        None,
        &mut out,
    );
    if horizon_client::mobs::render::layers_shown(mob) {
        let chest = mob.extra.slot_id(horizon_items::equipment::CHEST);
        game.player_cape_geometry(mob, chest, feet, 1.0, 0, &mut out);
        game.player_elytra_geometry(mob, chest, feet, 1.0, 0, &mut out);
        game.shoulder_parrots_geometry(mob, feet, 1.0, 0, &mut out);
        game.stuck_in_body_geometry(mob, id as i32, feet, 1.0, 0, &mut out);
    }
    let faces = out.chunks_exact(4).map(|q| std::array::from_fn(|i| q[i].pos)).collect();
    let player = game.remote_player_uuid(id).unwrap_or(u128::from(id));
    Some((player, feet.to_array(), faces))
}
