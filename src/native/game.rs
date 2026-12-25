// More of Meteor's calls into the game (horizon-mod.toml, [[native.module]] "meteor_game"): the table
// of mod_meteor_client::game, and the two halves of `SendMovementPacketsEvent`.
use super::*;
use crate::game::api_values::TryIntoEngine;
use horizon_protocol::packets::play::{self, Serverbound};

pub fn arm(game: &mut Game<'_>) {
    mod_meteor_client::game::arm(game as *mut Game<'_> as *mut (), &OPS);
}

pub static OPS: mod_meteor_client::game::Ops = mod_meteor_client::game::Ops {
    look: |g| [the(g).yaw, the(g).pitch],
    set_look: |g, [yaw, pitch]| {
        let game = the(g);
        game.yaw = yaw;
        game.pitch = pitch;
    },
    send_move,
    set_position: |g, [x, y, z]| {
        if let Some(p) = the(g).player.as_mut() {
            p.position = horizon_core::geometry::Vec3::new(x, y, z);
        }
    },
    is_destroying: |g| the(g).remote.as_ref().is_some_and(|r| r.is_destroying),
    beds_explode: |g| the(g).dimension_type().bed_rule.destroy_on_use,
    is_solid: |g, [x, y, z]| {
        let game = the(g);
        let state = game.world.block(x, y, z);
        game.res.facts().get(state).legacy_solid
    },
    attribute_index: |g, id| the(g).motion.attributes.id(id).map(|a| a.registry_id()),
    attack,
    send_attack: |g, id| {
        the(g).send_play(Serverbound::Attack(play::Attack { id: id as i32 }));
    },
    send_use_on: |g, pos, face, point, offhand, inside| {
        let game = the(g);
        let sequence = game.next_sequence();
        game.send_play(Serverbound::UseItemOn(play::UseItemOn {
            hand: i32::from(offhand),
            pos,
            face: i32::from(super::face_direction(face)),
            cursor: std::array::from_fn(|i| (point[i] - f64::from(pos[i])) as f32),
            inside,
            world_border: false,
            sequence,
        }));
    },
    send_use: |g, offhand, [yaw, pitch]| {
        let game = the(g);
        let sequence = game.next_sequence();
        game.send_play(Serverbound::UseItem(play::UseItem { hand: i32::from(offhand), sequence, yaw, pitch }));
    },
    send_punch: |g| {
        the(g).send_play(Serverbound::Punch(horizon_protocol::packets::Empty));
    },
    send_click: |g, slot, button, input, from| {
        let game = the(g);
        let Some(r) = game.remote.as_ref() else { return };
        let container = r.menu.as_ref().map_or(0, |m| m.0);
        let state = r.state_id_for(container);
        let stack = usize::try_from(from).ok().filter(|i| (9..36).contains(i)).and_then(|i| game.inventory.get(i)).cloned().flatten();
        let carried = game.hashed_stack(&stack);
        game.send(Serverbound::ContainerClick(play::ContainerClick { container, state, slot, button, input, changed: Vec::new(), carried }));
    },
    select_trade: |g, item| the(g).send(Serverbound::SelectTrade(play::SelectTrade { item })),
    send_tick_end: |g| the(g).send(Serverbound::ClientTickEnd(horizon_protocol::packets::Empty)),
    send_carried: |g, slot| {
        the(g).send_play(Serverbound::SetCarriedItem(play::SetCarriedItem { slot: slot.into() }));
    },
    sync_carried: |g| the(g).remote_send_carried(),
    swing: |g, offhand, attack| {
        let game = the(g);
        let animation = match game.held().and_then(|s| horizon_client::spear::Kinetic::of(&s.item)) {
            Some(k) if attack && !offhand => k.attack_animation(),
            _ => SwingAnimation::DEFAULT,
        };
        game.try_swing_hand(hand(offhand), animation);
    },
    use_item: |g, offhand| {
        let game = the(g);
        game.remote_send_carried();
        game.remote_use_item(hand(offhand))
    },
    release_item: |g| the(g).release_remote_use(),
    jump,
    attack_key: |g| the(g).left,
    use_key: |g| the(g).right,
    fall: |g| the(g).player.as_ref().map_or((0.0, false), |p| (p.fall_distance, p.collision.horizontal)),
    use_ticks: |g| the(g).using.map_or(0, |(_, ticks)| ticks as i32),
    potion_effects: |id| {
        horizon_client_core::potions::potion(id).map(|p| p.effects.iter().map(|e| e.0).collect()).unwrap_or_default()
    },
    reset_attack_strength: |g| the(g).attack_ticks = 0,
    set_velocity: |g, [x, y, z]| {
        if let Some(p) = the(g).player.as_mut() {
            p.velocity = horizon_core::geometry::Vec3::new(x, y, z);
        }
    },
    clear_block: |g, pos| the(g).set_block(pos, 0, true),
    set_block: |g, pos, state| {
        if let Ok(id) = state.try_into_engine(&()) {
            the(g).set_block(pos, id.0 as i32, true);
        }
    },
    abort_destroy: |g, pos| {
        use horizon_protocol::packets::play::{PlayerAction, Serverbound};
        the(g).send(Serverbound::PlayerAction(PlayerAction { action: 2, pos, direction: 1, sequence: 0 }));
    },
    cracked: |g, pos| {
        let game = the(g);
        let host: &dyn mod_api::ClientHost = &*game;
        game.destroying.values().any(|d| d.0 == pos)
            || host
                .local_player()
                .and_then(|p| p.block_breaking(host))
                .is_some_and(|b| matches!(b, mod_api::BlockBreakingState::Breaking { position, .. } if [position.x, position.y, position.z] == pos))
    },
    mob: |g, id| the(g).mobs.iter().find(|m| m.id == id).map(copy_mob),
    own_pose: |g| the(g).player_model.as_ref().map(pose),
};

fn hand(offhand: bool) -> Hand {
    if offhand { Hand::Off } else { Hand::Main }
}

/// The game checks the held item's attack range here, which vanilla does in `startAttack`: the
/// server alone judges a module's hit.
fn attack(g: *mut (), id: u32) {
    let game = the(g);
    let distance = [3.0, 2.0, 4.0, 1.0, 6.0, 0.5].into_iter().find(|&d| game.held_range_allows(d)).unwrap_or(3.0);
    game.remote_attack_entity(id as i32, distance);
}

fn jump(g: *mut ()) {
    let game = the(g);
    let Some(player) = game.player.as_mut() else { return };
    let mut world = horizon_client::motion::MotionWorld {
        entities: &[],
        player,
        scene: &mut game.world,
        assets: &game.pack.assets,
        collision_binding: game.collision,
        resources: game.motion,
        health: &game.health_resources,
        tag_items: Some(world_items!(game)),
        loop_context: &game.loop_context,
        damage_hooks: &game.damage_hooks,
        block_registries: Some(&game.pack.block_registries),
    };
    let _ = world.jump_from_ground();
}

fn pose(m: &horizon_client::mobs::Mob) -> mod_meteor_client::mobs::Pose {
    use horizon_client::pose::Pose as P;
    let stance = m.extra.avatar_pose;
    mod_meteor_client::mobs::Pose {
        limb_position: m.limb_position,
        limb_speed: [m.previous_limb_speed, m.limb_speed],
        body_yaw: [m.previous_body_yaw, m.body_yaw],
        head_yaw: [m.previous_head_yaw, m.head_yaw],
        pitch: [m.previous_head_pitch, m.head_pitch],
        age: m.age,
        visually_swimming: stance == P::Swimming || (!m.extra.fall_flying && stance == P::FallFlying),
        crouching: stance == P::Crouching,
        fall_flying: m.extra.fall_flying,
    }
}

pub fn copy_mob(mob: &horizon_client::mobs::Mob) -> mod_meteor_client::mobs::Mob {
    use mod_meteor_client::mobs::{Gear, Mob};
    let gear = std::array::from_fn(|slot| {
        let i = horizon_client::mobs::finalize::item_stack(mob, slot)?;
        Some(Gear {
            id: i.item.to_string(),
            count: i.count,
            damage: i.damage,
            enchantments: i.crafting_enchantments().iter().map(|(id, l)| (id.to_string(), *l)).collect(),
            custom_name: i.custom_name(),
        })
    });
    Mob {
        health: mob.health,
        max_health: horizon_client::mobs::finalize::max_health(mob),
        absorption: mob.absorption,
        baby: mob.is_baby(),
        gear,
        aggressive: mob.ai.aggressive,
        creepy: mob.extra.flag,
        hurt_time: mob.hurt_time,
        death_time: mob.death_time,
        pose: pose(mob),
        seen: 0,
    }
}

/// HEAD of `remote_attack_entity`: `MultiPlayerGameMode.attack`. False stops it.
pub fn attacking(game: &mut Game<'_>, id: i32) -> bool {
    super::meteor_native::arm(game);
    let host: &mut dyn mod_api::ClientHost = game;
    mod_meteor_client::game::attacking(host, id as u32)
}

/// HEAD of `remote_start_attack`.
pub fn start_attack(game: &mut Game<'_>) {
    super::meteor_native::arm(game);
    let host: &mut dyn mod_api::ClientHost = game;
    mod_meteor_client::modules::each_active(|m, b| b.do_attack(m, &mut *host));
    mod_meteor_client::game::finished();
}

/// HEAD of `apply_packet_body`.
pub fn received(game: &mut Game<'_>, packet: &play::Clientbound) {
    use mod_meteor_client::game::Received;
    use play::Clientbound as C;
    let mut post = |r: Received<'_>| {
        super::meteor_native::arm(game);
        let host: &mut dyn mod_api::ClientHost = &mut *game;
        mod_meteor_client::game::received(host, r);
        mod_meteor_client::game::finished();
    };
    match packet {
        C::EntityEvent(p) => post(Received::EntityEvent { id: p.id as u32, event: p.event }),
        C::AddEntity(p) => post(Received::Added(p.id as u32)),
        C::RemoveEntities(p) => {
            let ids: Vec<u32> = p.ids.iter().map(|&id| id as u32).collect();
            post(Received::Removed(&ids));
        }
        C::UpdateAttributes(p) => {
            for v in &p.values {
                post(Received::Attribute { id: p.id as u32, attribute: v.attribute, value: snapshot_value(v) });
            }
        }
        C::SetEntityData(p) => {
            for value in &p.values {
                if let (8, _, horizon_protocol::entity_data::Value::Byte(flags)) = value {
                    post(Received::LivingFlags { id: p.id as u32, flags: *flags as i8 });
                }
            }
        }
        C::DamageEvent(p) => post(Received::Damaged(p.id as u32)),
        C::SetTime(_) => post(Received::Time),
        C::PlayerCombatKill(p) => post(Received::CombatKill(p.id as u32)),
        _ => {}
    }
}

/// Its RETURN.
pub fn applied(game: &mut Game<'_>) {
    if !mod_meteor_client::game::has_added() {
        return;
    }
    super::meteor_native::arm(game);
    let host: &mut dyn mod_api::ClientHost = game;
    mod_meteor_client::game::added(host);
    mod_meteor_client::game::finished();
}

fn the<'a>(ptr: *mut ()) -> &'a mut Game<'a> {
    // SAFETY: `ptr` is the `Game` the mixin was given for the call it is armed in.
    unsafe { &mut *(ptr as *mut Game<'a>) }
}

fn send_move(g: *mut (), pos: Option<[f64; 3]>, look: Option<[f32; 2]>, on_ground: bool, collision: bool) {
    let flags = u8::from(on_ground) | u8::from(collision) << 1;
    let packet = match (pos, look) {
        (Some([x, y, z]), None) => Serverbound::MovePlayerPos(play::MovePlayerPos { x, y, z, flags }),
        (Some([x, y, z]), Some([yaw, pitch])) => {
            Serverbound::MovePlayerPosRot(play::MovePlayerPosRot { x, y, z, yaw, pitch, flags })
        }
        (None, Some([yaw, pitch])) => Serverbound::MovePlayerRot(play::MovePlayerRot { yaw, pitch, flags }),
        (None, None) => Serverbound::MovePlayerStatus(play::MovePlayerStatus { flags }),
    };
    the(g).send(packet);
}

/// HEAD of `remote_send_state`. `LocalPlayer.sendChanges` sends the input and, on foot, the sprint
/// before `sendPosition`, where Java's event sits, so those two go out here first.
pub fn movement_pre(game: &mut Game<'_>, input: u8) {
    // Sneak's packet mode and NoSlow: `sendChanges` reads the changed input everywhere
    let input = if mod_meteor_client::motion::send_sneaking() || mod_meteor_client::keys::shift_forced() { input | 32 } else { input };
    if game.local_player_removed() || game.remote.is_none() {
        return;
    }
    let Some(sprinting) = game.player.as_ref().map(|p| p.sprinting) else { return };
    let riding = game.riding.is_some();
    let mut out = Vec::new();
    if let Some(r) = game.remote.as_mut() {
        if input != r.last_input {
            r.last_input = input;
            out.push(Serverbound::PlayerInput(play::PlayerInput { flags: input }));
        }
        if !riding && sprinting != r.was_sprinting {
            r.was_sprinting = sprinting;
            out.push(Serverbound::PlayerCommand(play::PlayerCommand {
                id: r.entity_id,
                action: if sprinting { 1 } else { 2 },
                data: 0,
            }));
        }
    }
    out.into_iter().for_each(|p| game.send(p));
    super::meteor_native::arm(game);
    let own_camera = game.controls_camera();
    let host: &mut dyn mod_api::ClientHost = game;
    mod_meteor_client::game::movement_pre(host, own_camera);
}

/// Its RETURN.
pub fn movement_post(game: &mut Game<'_>) {
    if game.local_player_removed() || game.remote.is_none() || game.player.is_none() {
        return;
    }
    super::meteor_native::arm(game);
    let own_camera = game.controls_camera();
    let host: &mut dyn mod_api::ClientHost = game;
    mod_meteor_client::game::movement_post(host, own_camera);
}

// Hitboxes: `Entity.getPickRadius` and the other places Meteor widens a box.
use horizon_core::geometry::{Aabb, Vec3};
use mod_meteor_client::modules::combat::hitboxes;

/// `box.inflate(getPickRadius())` as `ProjectileUtil.getEntityHitResult` does it: only for entities whose own
/// box meets the search box (`player box.expandTowards(look * reach).inflate(1)`). `radius` is the entity's own.
pub fn pick_box(id: u32, b: Aabb, radius: f64, eye: [f64; 3], dir: [f64; 3], reach: f64) -> Aabb {
    let v = hitboxes::value(id);
    if v == 0.0 {
        return b.inflate(Vec3::new(radius, radius, radius));
    }
    let v = f64::from(v as f32);
    let [half, below, above] = hitboxes::body();
    let (mut lo, mut hi) = ([half, below, half], [half, above, half]);
    for a in 0..3 {
        let step = dir[a] * reach;
        lo[a] = eye[a] - lo[a] + step.min(0.0) - 1.0;
        hi[a] = eye[a] + hi[a] + step.max(0.0) + 1.0;
    }
    if b.intersects_corners(Vec3::new(lo[0], lo[1], lo[2]), Vec3::new(hi[0], hi[1], hi[2])) {
        b.inflate(Vec3::new(v, v, v))
    } else {
        b
    }
}

/// The picks whose targets return a borrow of the game: a helper may only have one lifetime to name there.
pub trait Picks {
    fn tnt(&self, reach: f64) -> Option<(&crate::game::tnt::PrimedTnt, f64)>;
    fn falling(&self, reach: f64) -> Option<(&crate::game::FallingBlock, f64)>;
}

impl Picks for Game<'_> {
    fn tnt(&self, reach: f64) -> Option<(&crate::game::tnt::PrimedTnt, f64)> {
        let hit = nearest(self, self.tnts.iter().enumerate().filter(|(_, t)| t.id != 0).map(|(i, t)| {
            (i, t.id, 0.0, self.client_copy_box(t.id, t.position, [0.98, 0.98, 0.15], t.bounds()))
        }));
        hit.filter(|h| h.1 < reach).map(|(i, d)| (&self.tnts[i], d))
    }
    fn falling(&self, reach: f64) -> Option<(&crate::game::FallingBlock, f64)> {
        let hit = nearest(self, self.falling.iter().enumerate().filter(|(_, f)| f.id != 0).map(|(i, f)| {
            (i, f.id, 0.0, self.client_falling_block_bounds(f))
        }));
        hit.filter(|h| h.1 < reach).map(|(i, d)| (&*self.falling[i], d))
    }
}

/// `getBoundingBox().inflate(getEntityValue(entity))` (ProjectileUtilMixin, EntityHitboxDebugRendererMixin).
pub fn wide_box(id: u32, b: Aabb) -> Aabb {
    let v = hitboxes::value(id);
    b.inflate(Vec3::new(v, v, v))
}

/// The nearest of `boxes` in view: the game's own loops over one kind of entity, with the widened boxes.
pub fn nearest(
    game: &Game<'_>,
    boxes: impl Iterator<Item = (usize, u32, f64, Aabb)>,
) -> Option<(usize, f64)> {
    let (eye, dir) = game.aim()?;
    let reach: f64 = game.entity_interaction_range();
    let mut best: Option<(usize, f64)> = None;
    for (i, id, radius, b) in boxes {
        if game.same_camera_vehicle_chain(id) {
            continue;
        }
        if let Some(t) = crate::game::ray_box(eye, dir, reach, pick_box(id, b, radius, eye, dir, reach))
            && best.is_none_or(|b| t < b.1)
        {
            best = Some((i, t));
        }
    }
    best
}

pub fn corners((lo, hi): ([f64; 3], [f64; 3])) -> Aabb {
    Aabb::new(Vec3::new(lo[0], lo[1], lo[2]), Vec3::new(hi[0], hi[1], hi[2]))
}
