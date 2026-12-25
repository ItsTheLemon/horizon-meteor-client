// Meteor's copy of the local player's tick: a support module compiled inside the game's `game::remote`
// module (horizon-mod.toml, [[native.module]] "meteor_motion"). It is `MotionWorld::local_tick` and what
// that runs, in the same order, with Meteor's hooks where its Java mixins sit (EntityMixin,
// LivingEntityMixin, PlayerMixin, LocalPlayerMixin). The game's own tick runs while no module needs it.
use super::*;
use horizon_client::landing::{FallEvent, SceneSound};
use horizon_gameplay::boats::Boat;
use horizon_client::motion::{MotionEvent, MotionWorld};
use horizon_client::pose::Pose;
use horizon_client::sprint::Keys;
use horizon_core::geometry::{Aabb, trig};
use horizon_core::position::BlockPos;
use horizon_world::edge_backoff::{self, EdgeBackoffInput, EdgeBackoffWorld};
use horizon_world::entity_move::{self, CollisionFlags, EntityMoveWorld, MoverType, MovementHistory};
use horizon_world::fluid_flow::FluidFlowWorld;
use horizon_world::living_air::{self, ClimbMotion, LivingAirWorld};
use horizon_world::living_fluid::{FluidTravelValues, LivingFluidWorld, TravelFluidTag};
use horizon_world::living_motion::{self, LivingMotionWorld};
use horizon_world::move_gate::MoveGate;
use horizon_world::movement_emission::MovementEmission;
use horizon_world::movement_restitution::{self, RestitutionInput, RestitutionWorld};
use horizon_world::registry::BlockStateId;
use mod_meteor_client::modules::movement::entity_control;
use mod_meteor_client::motion as hooks;

type MeteorError = Box<dyn std::error::Error>;

fn a3(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn v3(v: [f64; 3]) -> Vec3 {
    Vec3::new(v[0], v[1], v[2])
}

thread_local! {
    /// The player's tick has run here.
    static TICKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// It started a glide the server is still to hear of.
    static GLIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn take_ticked() -> bool {
    TICKED.replace(false)
}

/// `tick_local_player_body`'s motion step while a movement module is on. A stick's analog movement,
/// which Java has not got, stays with the game.
pub fn own_tick(game: &mut Game<'_>, keys: &Keys, window: i32, pushed: Vec3, glided: Option<bool>, entities: &[Aabb]) {
    TICKED.set(false);
    if game.screen == Screen::Dead || !hooks::needed() {
        return;
    }
    let keys = *keys;
    let Some(player) = game.player.as_mut() else { return };
    let was_gliding = player.fall_flying;
    player.client_side = true;
    // PowderSnowBlockMixin: the block's collision asks the player's boots
    let boots = player.leather_boots;
    player.leather_boots |= hooks::on_powder_snow();
    player.velocity = player.velocity.add_vector(pushed);
    player.spin_targets.clear();
    if player.auto_spin_attack_ticks > 0 {
        player.spin_targets.extend(game.mobs.iter().filter(|m| !m.removed).map(|m| (m.id, m.bounds())));
    }
    let done = game.with_client_motion_random(|game| {
        game.with_local_player_section_observer(|game| {
            let Some(player) = game.player.as_mut() else { return Ok(()) };
            let mut world = MotionWorld {
                entities,
                player,
                scene: &mut game.world,
                assets: &game.pack.assets,
                collision_binding: game.collision,
                resources: game.motion,
                health: &game.health_resources,
                loop_context: &game.loop_context,
                damage_hooks: &game.damage_hooks,
                tag_items: None,
                block_registries: None,
            };
            Kernel { w: &mut world }.local_tick(keys, window)
        })
    });
    if let Err(e) = done {
        eprintln!("[meteor-client] player tick: {e}");
    }
    if let Some(p) = game.player.as_mut() {
        p.leather_boots = boots;
    }
    TICKED.set(true);
    if glided.is_none() && !was_gliding && game.player.as_ref().is_some_and(|p| p.fall_flying) {
        GLIDE.set(true);
    }
}

/// `player.jumpFromGround()`, with Meteor's changes to it.
fn meteor_jump(game: &mut Game<'_>) -> Result<()> {
    meteor_world(game, |w| Kernel { w }.jump_from_ground()).unwrap_or(Ok(()))
}

/// Runs `f` on the player's body outside its tick.
fn meteor_world<R>(game: &mut Game<'_>, f: impl FnOnce(&mut MotionWorld<'_, '_, '_>) -> R) -> Option<R> {
    let entities = game.player_entity_collisions();
    let player = game.player.as_mut()?;
    let mut world = MotionWorld {
        entities: &entities,
        player,
        scene: &mut game.world,
        assets: &game.pack.assets,
        collision_binding: game.collision,
        resources: game.motion,
        health: &game.health_resources,
        loop_context: &game.loop_context,
        damage_hooks: &game.damage_hooks,
        tag_items: None,
        block_registries: None,
    };
    Some(f(&mut world))
}

struct Kernel<'k, 'p, 'w, 'r> {
    w: &'k mut MotionWorld<'p, 'w, 'r>,
}

impl Kernel<'_, '_, '_, '_> {
    /// `isInWater()` / `isInLava()`: false while Flight or NoSlow's fluid-drag is on.
    fn water(&self) -> bool {
        self.w.player.fluids.was_touching_water && !hooks::dry()
    }
    fn lava(&self) -> bool {
        self.w.player.is_in_lava() && !hooks::dry()
    }
    fn name(&self, state: BlockStateId) -> String {
        self.w.assets.registry.state(state).map_or_else(String::new, |s| s.name.to_string())
    }
    /// `isFallFlying()`.
    fn gliding(&mut self) -> bool {
        let real = self.w.player.fall_flying;
        let gliding = hooks::gliding(real, self.w.player.ground.on_ground);
        if gliding && !real && hooks::recast() {
            self.w.player.fall_flying = true;
        }
        gliding
    }
    /// `isMovingSlowly()`.
    fn moving_slowly(&mut self, in_water: bool) -> bool {
        let gliding = self.gliding();
        let p = &self.w.player;
        let crawling = (p.pose == Pose::Swimming || (!gliding && p.pose == Pose::FallFlying)) && !in_water;
        if hooks::no_sneak_slow() { crawling } else { p.local_crouching || crawling }
    }

    fn local_tick(&mut self, mut keys: Keys, window: i32) -> Result<()> {
        if hooks::no_shift() {
            self.w.player.shift_key_down = false;
        }
        self.w.player.health.advance_clock();
        let (fall, push) = (self.w.player.fall_distance, self.w.player.velocity);
        self.w.fluid_base_tick()?;
        let pushed = self.w.player.velocity;
        if pushed != push {
            let by = hooks::fluid_push([pushed.x - push.x, pushed.y - push.y, pushed.z - push.z]);
            self.w.player.velocity = push.add_vector(v3(by));
        }
        if hooks::dry() {
            self.w.player.swimming = false;
            if self.w.player.is_in_lava() && !self.w.player.fluids.was_touching_water {
                self.w.player.fall_distance = fall;
            }
        }
        self.w.update_local_crouching()?;
        let p = &mut *self.w.player;
        p.was_auto_jump = p.auto_jump_time > 0;
        if p.was_auto_jump {
            p.auto_jump_time -= 1;
            keys.jump = true;
        }
        let in_water = self.water();
        self.sprint(keys, in_water, window)?;
        self.w.player.shift_key_down = keys.shift && !hooks::no_shift();
        let direction = keys.direction();
        self.w.player.move_vector = direction;
        let sneak = if direction != [0.0, 0.0] && self.moving_slowly(in_water) {
            Some(self.w.player.attribute("minecraft:sneaking_speed")? as f32)
        } else {
            None
        };
        let item = self.w.player.item_use_speed.filter(|_| !hooks::no_item_slow());
        let modified = horizon_client::input::modify_input(direction, item, sneak);
        self.w.player.applied_input = modified;
        self.simulation_tick(modified, keys.jump)
    }

    /// The sprint part of `LocalPlayer.aiStep` (`SprintState::tick`), with LocalPlayerMixin's
    /// `modifyIsWalking`, `modifyAiStep` and `wrapSetSprinting`.
    fn sprint(&mut self, keys: Keys, in_water: bool, window: i32) -> Result<()> {
        let under_water = self.w.player.is_under_water();
        let gliding = self.gliding();
        let moving_slowly = self.moving_slowly(in_water);
        let rage = hooks::rage_sprint();
        let p = &mut *self.w.player;
        let [xxa, zza] = p.applied_input;
        let any_input = xxa.abs() > 1.0e-5 || zza.abs() > 1.0e-5;
        let mut s = p.sprint_input;
        if s.trigger_time > 0 {
            s.trigger_time -= 1;
        }
        let old_shift = s.previous_shift;
        // `keys.direction()` is what `hasForwardImpulse` reads
        let forward = match (keys.analog, keys.stick) {
            (Some(_), Some([ahead, ..])) => ahead,
            _ => keys.direction()[1] > 1.0e-5,
        };
        let old_forward = if rage { any_input } else { s.previous_forward };
        s.previous_forward = forward;
        s.previous_shift = keys.shift;
        if old_shift || p.item_use_slows_sprint || keys.backward {
            s.trigger_time = 0;
        }
        if keys.sprint_suppressed {
            s.trigger_time = 0;
            p.sprint_input = s;
            return if p.sprinting { p.set_sprinting(false) } else { Ok(()) };
        }
        let shallow_water = in_water && !under_water;
        let possible = |shallow_allowed: bool| {
            !p.mobility_restricted && (hooks::no_hunger() || p.health.food.has_enough_food() || p.may_fly) && (shallow_allowed || !shallow_water)
        };
        let walking = match (rage, under_water) {
            (false, _) => forward,
            (true, true) => any_input,
            (true, false) => zza.abs() > 0.8 || xxa.abs() > 0.8,
        };
        let can_start = !p.sprinting
            && walking
            && possible(p.flying)
            && !p.item_use_slows_sprint
            && (!gliding || under_water)
            && (!moving_slowly || under_water);
        let mut sprinting = p.sprinting;
        let stop_swimming = !possible(true) || !in_water || (!forward && !p.ground.on_ground && !keys.shift);
        let stop_running = !possible(p.flying) || !forward || (p.collision.horizontal && !p.collision.minor);
        if can_start {
            if !old_forward {
                if s.trigger_time > 0 {
                    p.set_sprinting(true)?;
                    sprinting = true;
                } else {
                    s.trigger_time = window.clamp(0, 10);
                }
            }
            if keys.sprint {
                p.set_sprinting(true)?;
                sprinting = true;
            }
        }
        if sprinting {
            if p.swimming {
                if stop_swimming {
                    p.set_sprinting(false)?;
                }
            } else if stop_running && hooks::may_stop_sprint(in_water) {
                p.set_sprinting(false)?;
            }
        }
        p.sprint_input = s;
        Ok(())
    }

    fn simulation_tick(&mut self, direction: [f32; 2], jumping: bool) -> Result<()> {
        self.w.tick_environment_damage()?;
        let previous = self.w.player.position;
        self.movement_tick(direction, jumping)?;
        self.w.apply_fire_contact()?;
        self.w.player.refresh_attributes()?;
        self.w.update_player_pose()?;
        self.w.check_movement_statistics(previous.vector_to(self.w.player.position))?;
        let rules = self.w.scene.health_rules;
        self.w.player.food_tick(
            self.w.loop_context,
            &mut horizon_client::health::DamageLevel::of(
                self.w.scene,
                self.w.assets.registry,
                self.w.tag_items,
                self.w.block_registries,
                self.w.damage_hooks,
            ),
            self.w.health,
            rules,
        )
    }

    fn movement_tick(&mut self, direction: [f32; 2], jumping: bool) -> Result<()> {
        let p = &mut *self.w.player;
        p.was_in_powder_snow = p.in_powder_snow;
        p.in_powder_snow = false;
        p.old_position = p.position;
        p.peaceful_regeneration(self.w.loop_context, self.w.scene.health_rules)?;
        let (was_jumping, toggled, jumped) = p.creative_flight_toggle(jumping, true);
        if jumped {
            self.jump_from_ground()?;
        }
        let (water, lava) = (self.water(), self.lava());
        let ending = std::mem::take(&mut self.w.player.glide_ending);
        if ending && !self.w.player.server_owns_glide {
            self.w.player.fall_flying = false;
        }
        let p = &*self.w.player;
        let can_glide = p.glider && !p.ground.on_ground && !p.flying && p.status.levitation.is_none() && !water && !lava;
        if jumping && !toggled && !was_jumping && !self.w.climbable()? && !self.gliding() && can_glide {
            self.w.player.fall_flying = true;
        }
        if self.gliding() {
            let p = &mut *self.w.player;
            if p.velocity.y > -0.5 && p.fall_distance > 1.0 {
                p.fall_distance = 1.0;
            }
            let still = p.glider && !p.ground.on_ground && !p.flying && p.status.levitation.is_none();
            if !still {
                if !p.server_owns_glide {
                    p.glide_ending = true;
                }
            } else if (p.fall_fly_ticks + 1) % 10 == 0 && ((p.fall_fly_ticks + 1) / 10) % 2 == 0 {
                p.glider_wear += 1;
            }
        }
        let p = &mut *self.w.player;
        if p.shift_key_down && !p.flying && water {
            p.velocity.y += f64::from(-0.04f32);
        }
        if p.flying {
            let ya = i32::from(jumping) - i32::from(p.shift_key_down);
            if ya != 0 {
                p.velocity.y += f64::from(ya as f32 * p.flying_speed * 3.0);
            }
        }
        let [x, z] = std::mem::take(&mut p.nudge);
        if !hooks::no_block_push() {
            if let Some(x) = x {
                p.velocity.x = x;
            }
            if let Some(z) = z {
                p.velocity.z = z;
            }
        }
        self.living_tick(direction, jumping && !self.w.player.flying)?;
        let gliding = self.gliding();
        let p = &mut *self.w.player;
        if gliding {
            p.fall_fly_ticks += 1;
        } else {
            p.fall_fly_ticks = 0;
        }
        if p.spectator {
            p.ground.on_ground = false;
        }
        if p.flying {
            p.fall_distance = 0.0;
            if p.ground.on_ground && !p.spectator {
                p.flying = false;
            }
        }
        p.head_yaw = p.yaw;
        p.speed = p.attribute("minecraft:movement_speed")? as f32;
        Ok(())
    }

    /// `LivingEntity.aiStep` (`MotionWorld::dry_tick`).
    fn living_tick(&mut self, direction: [f32; 2], jumping: bool) -> Result<()> {
        let p = &mut *self.w.player;
        if p.no_jump_delay > 0 {
            p.no_jump_delay -= 1;
        }
        if p.status.slow_falling || p.status.levitation.is_some() {
            p.fall_distance = 0.0;
        }
        let v = &mut p.velocity;
        if v.x * v.x + v.z * v.z < 9.0e-6 {
            (v.x, v.z) = (0.0, 0.0);
        }
        if v.y.abs() < 0.003 {
            v.y = 0.0;
        }
        p.jumping = jumping;
        let mut input = Vec3::new(f64::from(direction[0]), 0.0, f64::from(direction[1]));
        if p.health.dead_or_dying() {
            p.jumping = false;
            input.x = 0.0;
            input.z = 0.0;
        }
        self.jump_phase()?;
        let before = self.w.player.bounds();
        self.travel(input)?;
        if self.w.player.block_effects {
            self.effects_from_blocks()?;
        }
        self.w.update_soul_speed_block()?;
        if self.w.player.auto_spin_attack_ticks > 0 {
            let p = &mut *self.w.player;
            p.auto_spin_attack_ticks -= 1;
            let swept = before.union_bounds(p.bounds());
            if let Some(&(id, _)) = p.spin_targets.iter().find(|(_, b)| b.intersects(swept)) {
                p.spin_hit = Some(id);
                p.auto_spin_attack_ticks = 0;
                p.velocity = p.velocity.scale(-0.2);
            } else if p.collision.horizontal {
                p.auto_spin_attack_ticks = 0;
            }
        }
        Ok(())
    }

    /// `applyEffectsFromBlocks`, where cobwebs, berry bushes and powder snow hold the player.
    fn effects_from_blocks(&mut self) -> Result<()> {
        let (fall, stuck) = (self.w.player.fall_distance, self.w.player.stuck_multiplier);
        let b = self.w.player.bounds();
        let (lo, hi) = (b.min_position(), b.max_position());
        for x in lo.x.floor() as i32..=hi.x.floor() as i32 {
            for y in lo.y.floor() as i32..=hi.y.floor() as i32 {
                for z in lo.z.floor() as i32..=hi.z.floor() as i32 {
                    let state = EntityMoveWorld::block_state(&mut *self.w, BlockPos::new(x, y, z))?;
                    if self.w.assets.registry.state(state).is_some_and(|s| s.name == "minecraft:bubble_column") {
                        hooks::in_bubble_column();
                    }
                }
            }
        }
        // SlimeBlock.stepOn drags the walk first of all; NoSlow takes that back
        let was = self.w.player.velocity;
        let drag = hooks::no_slime_drag()
            && self.w.player.ground.on_ground
            && !self.w.player.shift_key_down
            && was.y.abs() < 0.1
            && {
                let on = EntityMoveWorld::legacy_on_position(&mut *self.w)?;
                let state = EntityMoveWorld::block_state(&mut *self.w, on)?;
                self.name(state) == "minecraft:slime_block"
            };
        self.w.apply_effects_from_blocks()?;
        if drag {
            let scale = 0.4 + was.y.abs() * 0.2;
            let v = &mut self.w.player.velocity;
            let back = |now: f64, was: f64| if now == was * scale { was } else { now - was * scale + was };
            (v.x, v.z) = (back(v.x, was.x), back(v.z, was.z));
        }
        let now = self.w.player.stuck_multiplier;
        if now != stuck && now != Vec3::ZERO && !hooks::may_be_stuck(a3(now)) {
            self.w.player.stuck_multiplier = stuck;
            self.w.player.fall_distance = fall;
        }
        Ok(())
    }

    fn jump_phase(&mut self) -> Result<()> {
        let (in_lava, touching) = (self.lava(), self.water());
        let p = &mut *self.w.player;
        if !p.jumping || p.flying {
            p.no_jump_delay = 0;
            return Ok(());
        }
        let height = p.fluid_height(if in_lava { horizon_client::motion::LAVA } else { horizon_client::motion::WATER });
        let in_water = touching && height > 0.0;
        let threshold = p.fluid_jump_threshold();
        let on_ground = p.ground.on_ground;
        if in_water && !(on_ground && height <= threshold) || in_lava && !(on_ground && height <= threshold) {
            p.velocity.y += f64::from(0.04f32);
        } else if (on_ground || in_water && height <= threshold) && p.no_jump_delay == 0 {
            self.jump_from_ground()?;
            self.w.player.no_jump_delay = 10;
        }
        Ok(())
    }

    /// `LivingEntity.jumpFromGround` with LivingEntityMixin's yaw and sprint, and
    /// `getBlockJumpFactor` times `JumpVelocityMultiplierEvent`.
    fn jump_from_ground(&mut self) -> Result<()> {
        let before = self.w.player.velocity;
        self.w.jump_from_ground()?;
        let [xxa, zza] = self.w.player.applied_input;
        let jump = hooks::jump(self.w.player.yaw, self.w.player.sprinting, xxa, zza);
        let strength = LivingMotionWorld::jump_strength(&mut *self.w)? as f32;
        let factor = LivingMotionWorld::block_jump_factor(&mut *self.w)? * jump.multiplier;
        let boost = living_motion::jump_boost_power(&mut *self.w)?;
        let power = LivingMotionWorld::adjust_jump_power(&mut *self.w, strength * factor + boost);
        if power <= jump.threshold {
            self.w.player.velocity = before;
            return Ok(());
        }
        let mut v = before;
        v.y = f64::from(power).max(v.y);
        if jump.sprinting {
            let angle = f64::from(jump.yaw * trig::DEG_TO_RAD);
            v.x += f64::from(-trig::sin(angle)) * 0.2;
            v.z += f64::from(trig::cos(angle)) * 0.2;
        }
        self.w.player.velocity = v;
        Ok(())
    }

    /// `Player.travel`.
    fn travel(&mut self, input: Vec3) -> Result<()> {
        let mut gate = MoveGate::new();
        let passenger = self.w.player.is_passenger;
        if !passenger && self.w.player.swimming {
            let p = &*self.w.player;
            let look_y = horizon_world::view_direction::view_vector(p.pitch, p.yaw).y;
            let near_surface = BlockPos::containing(Vec3::new(p.position.x, p.position.y + 1.0 - 0.1, p.position.z));
            let jumping = p.jumping;
            if look_y <= 0.0
                || jumping
                || FluidFlowWorld::fluid(&mut *self.w, near_surface)?.kind() != horizon_world::fluid::FluidKind::Empty
            {
                let blend = if look_y < -0.2 { 0.085 } else { 0.06 };
                let p = &mut *self.w.player;
                p.velocity.y += (look_y - p.velocity.y) * blend;
            }
        }
        let flying_y = (!passenger && self.w.player.flying).then_some(self.w.player.velocity.y);
        self.living_travel(&mut gate, input)?;
        if let Some(y) = flying_y {
            self.w.player.velocity.y = y * 0.6;
        }
        Ok(())
    }

    /// `LivingEntity.travel`, with `canStandOnFluid` asked (`CanWalkOnFluidEvent`).
    fn living_travel(&mut self, gate: &mut MoveGate, input: Vec3) -> Result<()> {
        if !self.w.player.flying && (self.water() || self.lava()) && !self.stands_on_fluid()? {
            horizon_world::living_fluid::travel_in_fluid(self, gate, input)?;
        } else if self.gliding() {
            if self.w.climbable()? {
                living_air::travel_in_air(self, gate, input)?;
                self.w.player.fall_flying = false;
            } else {
                self.travel_fall_flying(gate)?;
            }
        } else {
            living_air::travel_in_air(self, gate, input)?;
        }
        Ok(())
    }

    fn stands_on_fluid(&mut self) -> Result<bool> {
        let feet = BlockPos::containing(self.w.player.position);
        let kind = FluidFlowWorld::fluid(&mut *self.w, feet)?.kind();
        Ok(hooks::walk_on_fluid(kind.name()))
    }

    fn travel_fall_flying(&mut self, gate: &mut MoveGate) -> Result<()> {
        let v = self.w.player.velocity;
        let move_h = (v.x * v.x + v.z * v.z).sqrt();
        let gravity = living_motion::effective_gravity(&mut *self.w)?;
        let next = fall_flying_movement(v, self.w.player.pitch, self.w.player.yaw, gravity);
        self.w.player.velocity = next;
        LivingAirWorld::move_self(self, gate, next)?;
        if self.w.player.collision.horizontal {
            let v = self.w.player.velocity;
            let after_h = (v.x * v.x + v.z * v.z).sqrt();
            let dmg = ((move_h - after_h) * 10.0 - 3.0) as f32;
            if dmg > 0.0 {
                let sound = if dmg as i32 > 4 { SceneSound::BigFall } else { SceneSound::SmallFall };
                self.w.player.events.push(MotionEvent::Fall(FallEvent::Sound { sound, position: None, volume: 1.0, pitch: 1.0 }));
            }
        }
        Ok(())
    }

    /// Runs `f` with the blocks a `CollisionShapeEvent` made solid around `bounds`.
    fn solid<R>(&mut self, bounds: Aabb, f: impl FnOnce(&mut Self) -> R) -> R {
        let (lo, hi) = (bounds.min_position(), bounds.max_position());
        let extra = hooks::solid_shapes(a3(lo), a3(hi));
        if extra.is_empty() {
            return f(self);
        }
        let mut all = self.w.entities.to_vec();
        all.extend(extra.iter().map(|b| Aabb::new(Vec3::new(b[0], b[1], b[2]), Vec3::new(b[3], b[4], b[5]))));
        let before = self.w.entities;
        // SAFETY: `all` outlives the call, and the field is put back before it is dropped.
        self.w.entities = unsafe { std::slice::from_raw_parts(all.as_ptr(), all.len()) };
        let r = f(self);
        self.w.entities = before;
        r
    }
}

/// `LivingEntity.updateFallFlyingMovement` (`motion.rs::fall_flying_movement`).
fn fall_flying_movement(v: Vec3, pitch: f32, yaw: f32, gravity: f64) -> Vec3 {
    let look = horizon_world::view_direction::view_vector(pitch, yaw);
    let lean = pitch * trig::DEG_TO_RAD;
    let look_h = (look.x * look.x + look.z * look.z).sqrt();
    let move_h = (v.x * v.x + v.z * v.z).sqrt();
    let lift = horizon_core::jmath::cos(f64::from(lean)).powi(2);
    let mut m = Vec3::new(v.x, v.y + gravity * (-1.0 + lift * 0.75), v.z);
    if m.y < 0.0 && look_h > 0.0 {
        let convert = m.y * -0.1 * lift;
        m = Vec3::new(m.x + look.x * convert / look_h, m.y + convert, m.z + look.z * convert / look_h);
    }
    if lean < 0.0 && look_h > 0.0 {
        let convert = move_h * f64::from(-trig::sin(f64::from(lean))) * 0.04;
        m = Vec3::new(m.x - look.x * convert / look_h, m.y + convert * 3.2, m.z - look.z * convert / look_h);
    }
    if look_h > 0.0 {
        m = Vec3::new(m.x + (look.x / look_h * move_h - m.x) * 0.1, m.y, m.z + (look.z / look_h * move_h - m.z) * 0.1);
    }
    Vec3::new(m.x * f64::from(0.99_f32), m.y * f64::from(0.98_f32), m.z * f64::from(0.99_f32))
}

impl EntityMoveWorld for Kernel<'_, '_, '_, '_> {
    type Error = MeteorError;
    fn back_off_edge(&mut self, movement: Vec3, mover: MoverType) -> Result<Vec3> {
        let p = &*self.w.player;
        let input = EdgeBackoffInput {
            movement,
            bounds: p.bounds(),
            flying: p.flying,
            self_or_player: matches!(mover, MoverType::SelfMovement | MoverType::Player),
            fall_distance: p.fall_distance,
            query_budget: 1_000_000,
        };
        edge_backoff::back_off_from_edge(self, input).map_err(|e| std::io::Error::other(e.to_string()).into())
    }
    fn collide(&mut self, movement: Vec3) -> Result<Vec3> {
        let step = self.w.player.attribute("minecraft:step_height")?;
        let reach = self.w.player.bounds().expand_towards(movement).expand_towards(Vec3::new(0.0, step, 0.0));
        self.solid(reach, |k| EntityMoveWorld::collide(&mut *k.w, movement))
    }
    fn restitute(&mut self, state: BlockStateId, x: bool, z: bool, resolved: Vec3) -> Result<()> {
        let input = RestitutionInput {
            block: state,
            collided_x: x,
            collided_z: z,
            vertical_collision: self.w.player.collision.vertical,
            collision_below: self.w.player.collision.below,
            living: true,
            resolved_movement: resolved,
            fall_distance: self.w.player.fall_distance,
        };
        movement_restitution::restitute_movement(self, input)
    }
    fn block_speed_factor(&mut self) -> Result<f32> {
        // packet fly glides without the flag
        let real = self.w.player.fall_flying;
        self.w.player.fall_flying = self.gliding();
        // EntityMixin.modifyBlockSpeedFactor: soul sand or honey counts as stone
        if hooks::any_block_like_stone() && !self.w.player.flying && !self.w.player.fall_flying {
            self.w.player.fall_flying = real;
            let feet = self.w.player.position;
            let feet = BlockPos::new(feet.x.floor() as i32, feet.y.floor() as i32, feet.z.floor() as i32);
            let below = LivingAirWorld::movement_support_position(&mut *self.w)?;
            let mut factor = |k: &mut Self, at: BlockPos| -> Result<(f32, String)> {
                let state = EntityMoveWorld::block_state(&mut *k.w, at)?;
                let name = k.name(state);
                let slow = matches!(name.as_str(), "minecraft:soul_sand" | "minecraft:honey_block") && !hooks::block_like_stone(&name);
                Ok((if slow { 0.4 } else { 1.0 }, name))
            };
            let (mut f, name) = factor(self, feet)?;
            if f == 1.0 && !matches!(name.as_str(), "minecraft:water" | "minecraft:bubble_column") {
                f = factor(self, below)?.0;
            }
            let efficiency = self.w.player.attribute("minecraft:movement_efficiency")? as f32;
            return Ok(f + efficiency * (1.0 - f));
        }
        let factor = EntityMoveWorld::block_speed_factor(&mut *self.w);
        self.w.player.fall_flying = real;
        factor
    }
    fn no_physics(&self) -> bool {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::no_physics(&*self.w)
    }
    fn position(&self) -> Vec3 {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::position(&*self.w)
    }
    fn set_position(&mut self, position: Vec3) -> std::result::Result<(), MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::set_position(&mut *self.w, position)
    }
    fn record_movement(&mut self, mover: MoverType, movement: Vec3) -> std::result::Result<(), MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::record_movement(&mut *self.w, mover, movement)
    }
    fn collision_flags(&self) -> CollisionFlags {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::collision_flags(&*self.w)
    }
    fn set_collision_flags(&mut self, flags: CollisionFlags) {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::set_collision_flags(&mut *self.w, flags)
    }
    fn limit_piston_movement(&mut self, movement: Vec3) -> std::result::Result<Vec3, MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::limit_piston_movement(&mut *self.w, movement)
    }
    fn stuck_multiplier(&self) -> Vec3 {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::stuck_multiplier(&*self.w)
    }
    fn set_stuck_multiplier(&mut self, value: Vec3) {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::set_stuck_multiplier(&mut *self.w, value)
    }
    fn velocity(&mut self) -> std::result::Result<Vec3, MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::velocity(&mut *self.w)
    }
    fn set_velocity(&mut self, value: Vec3) -> std::result::Result<(), MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::set_velocity(&mut *self.w, value)
    }
    fn fall_distance(&self) -> f64 {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::fall_distance(&*self.w)
    }
    fn fall_reset_clip(&mut self, from: Vec3, to: Vec3) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::fall_reset_clip(&mut *self.w, from, to)
    }
    fn reset_fall_distance(&mut self) -> std::result::Result<(), MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::reset_fall_distance(&mut *self.w)
    }
    fn movement_history(&mut self) -> &mut MovementHistory {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::movement_history(&mut *self.w)
    }
    fn locally_authoritative(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::locally_authoritative(&mut *self.w)
    }
    fn set_on_ground_with_movement(&mut self, below: bool, horizontal: bool, movement: Vec3) -> std::result::Result<(), MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::set_on_ground_with_movement(&mut *self.w, below, horizontal, movement)
    }
    fn minor_horizontal_collision(&mut self, movement: Vec3) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::minor_horizontal_collision(&mut *self.w, movement)
    }
    fn legacy_on_position(&mut self) -> std::result::Result<BlockPos, MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::legacy_on_position(&mut *self.w)
    }
    fn block_state(&mut self, p: BlockPos) -> std::result::Result<BlockStateId, MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::block_state(&mut *self.w, p)
    }
    fn on_ground(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::on_ground(&mut *self.w)
    }
    fn touching_unloaded_chunk(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::touching_unloaded_chunk(&mut *self.w)
    }
    fn check_fall_damage(&mut self, dy: f64, on_ground: bool, state: BlockStateId, p: BlockPos) -> std::result::Result<(), MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::check_fall_damage(&mut *self.w, dy, on_ground, state, p)
    }
    fn removed(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::removed(&mut *self.w)
    }
    fn can_simulate(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::can_simulate(&mut *self.w)
    }
    fn client_side(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::client_side(&mut *self.w)
    }
    fn movement_emission(&mut self) -> std::result::Result<MovementEmission, MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::movement_emission(&mut *self.w)
    }
    fn passenger(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::passenger(&mut *self.w)
    }
    fn apply_movement_emission(&mut self, emission: MovementEmission, resolved: Vec3, p: BlockPos, state: BlockStateId) -> std::result::Result<(), MeteorError> {
        <MotionWorld<'_, '_, '_> as EntityMoveWorld>::apply_movement_emission(&mut *self.w, emission, resolved, p, state)
    }
}

impl LivingAirWorld for Kernel<'_, '_, '_, '_> {
    type Error = MeteorError;
    fn block_friction(&mut self, p: BlockPos) -> Result<f32> {
        let friction = LivingAirWorld::block_friction(&mut *self.w, p)?;
        let state = EntityMoveWorld::block_state(&mut *self.w, p)?;
        Ok(hooks::friction(&self.name(state), friction))
    }
    fn speed(&mut self) -> Result<f32> {
        let speed = LivingAirWorld::speed(&mut *self.w)?;
        Ok(hooks::speed(speed, self.w.player.sprinting))
    }
    fn flying_speed(&mut self) -> Result<f32> {
        let speed = LivingAirWorld::flying_speed(&mut *self.w)?;
        Ok(hooks::flying_speed().unwrap_or(speed))
    }
    fn move_self(&mut self, _gate: &mut MoveGate, movement: Vec3) -> Result<()> {
        // `getDeltaMovement()` itself is what vanilla passes: a change to the event's vector is a
        // change to the player's movement
        let movement = v3(hooks::player_move(a3(movement), movement == self.w.player.velocity));
        let before = self.w.player.position;
        entity_move::move_entity(self, MoverType::SelfMovement, movement)?;
        let after = self.w.player.position;
        self.w.update_auto_jump((after.x - before.x) as f32, (after.z - before.z) as f32)
    }
    fn movement_support_position(&mut self) -> std::result::Result<BlockPos, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::movement_support_position(&mut *self.w)
    }
    fn on_ground(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::on_ground(&mut *self.w)
    }
    fn friction_modifier(&mut self) -> std::result::Result<f64, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::friction_modifier(&mut *self.w)
    }
    fn yaw(&mut self) -> std::result::Result<f32, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::yaw(&mut *self.w)
    }
    fn velocity(&self) -> Vec3 {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::velocity(&*self.w)
    }
    fn set_velocity(&mut self, velocity: Vec3) -> std::result::Result<(), MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::set_velocity(&mut *self.w, velocity)
    }
    fn on_climbable(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::on_climbable(&mut *self.w)
    }
    fn reset_fall_distance(&mut self) -> std::result::Result<(), MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::reset_fall_distance(&mut *self.w)
    }
    fn in_scaffolding(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::in_scaffolding(&mut *self.w)
    }
    fn suppressing_ladder_slide(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::suppressing_ladder_slide(&mut *self.w)
    }
    fn is_player_class(&self) -> bool {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::is_player_class(&*self.w)
    }
    fn horizontal_collision(&self) -> bool {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::horizontal_collision(&*self.w)
    }
    fn jumping(&self) -> bool {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::jumping(&*self.w)
    }
    fn was_in_powder_snow(&self) -> bool {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::was_in_powder_snow(&*self.w)
    }
    fn can_walk_powder_snow(&mut self) -> std::result::Result<bool, MeteorError> {
        Ok(hooks::on_powder_snow() || <MotionWorld<'_, '_, '_> as LivingAirWorld>::can_walk_powder_snow(&mut *self.w)?)
    }
    fn levitation_amplifier(&mut self) -> std::result::Result<Option<i32>, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::levitation_amplifier(&mut *self.w)
    }
    fn is_client_side(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::is_client_side(&mut *self.w)
    }
    fn has_chunk_at(&mut self, position: BlockPos) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::has_chunk_at(&mut *self.w, position)
    }
    fn effective_gravity(&mut self) -> std::result::Result<f64, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::effective_gravity(&mut *self.w)
    }
    fn y(&self) -> f64 {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::y(&*self.w)
    }
    fn minimum_y(&mut self) -> std::result::Result<i32, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::minimum_y(&mut *self.w)
    }
    fn discard_friction(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::discard_friction(&mut *self.w)
    }
    fn air_drag_modifier(&mut self) -> std::result::Result<f64, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::air_drag_modifier(&mut *self.w)
    }
    fn omnidirectional_air_mover(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::omnidirectional_air_mover(&mut *self.w)
    }
    fn climb_motion(&mut self) -> std::result::Result<ClimbMotion, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingAirWorld>::climb_motion(&mut *self.w)
    }
}

impl LivingFluidWorld for Kernel<'_, '_, '_, '_> {
    fn in_water(&mut self) -> Result<bool> {
        Ok(self.water())
    }
    fn is_free(&mut self, offset: Vec3) -> Result<bool> {
        let bounds = self.w.player.bounds().move_by(offset);
        self.solid(bounds, |k| LivingFluidWorld::is_free(&mut *k.w, offset))
    }
    fn sprinting(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingFluidWorld>::sprinting(&mut *self.w)
    }
    fn water_slow_down(&mut self) -> std::result::Result<f32, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingFluidWorld>::water_slow_down(&mut *self.w)
    }
    fn water_movement_efficiency(&mut self) -> std::result::Result<f64, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingFluidWorld>::water_movement_efficiency(&mut *self.w)
    }
    fn dolphins_grace(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingFluidWorld>::dolphins_grace(&mut *self.w)
    }
    fn fluid_height(&mut self, tag: TravelFluidTag) -> std::result::Result<f64, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingFluidWorld>::fluid_height(&mut *self.w, tag)
    }
    fn fluid_jump_threshold(&mut self) -> std::result::Result<f64, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingFluidWorld>::fluid_jump_threshold(&mut *self.w)
    }
    fn is_vehicle(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingFluidWorld>::is_vehicle(&mut *self.w)
    }
    fn can_float_while_ridden(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as LivingFluidWorld>::can_float_while_ridden(&mut *self.w)
    }
    fn fluid_travel_listened(&self) -> bool {
        <MotionWorld<'_, '_, '_> as LivingFluidWorld>::fluid_travel_listened(&*self.w)
    }
    fn edit_fluid_travel(&mut self, lava_deep: Option<bool>, values: &mut FluidTravelValues) {
        <MotionWorld<'_, '_, '_> as LivingFluidWorld>::edit_fluid_travel(&mut *self.w, lava_deep, values)
    }
}

impl RestitutionWorld for Kernel<'_, '_, '_, '_> {
    type Error = MeteorError;
    fn suppressing_bounce(&mut self) -> Result<bool> {
        Ok(hooks::cancel_bounce() || RestitutionWorld::suppressing_bounce(&mut *self.w)?)
    }
    fn entity_bounciness(&mut self) -> std::result::Result<f64, MeteorError> {
        <MotionWorld<'_, '_, '_> as RestitutionWorld>::entity_bounciness(&mut *self.w)
    }
    fn velocity(&mut self) -> std::result::Result<Vec3, MeteorError> {
        <MotionWorld<'_, '_, '_> as RestitutionWorld>::velocity(&mut *self.w)
    }
    fn effective_gravity(&mut self) -> std::result::Result<f64, MeteorError> {
        <MotionWorld<'_, '_, '_> as RestitutionWorld>::effective_gravity(&mut *self.w)
    }
    fn block_suppresses_bounce(&mut self, block: BlockStateId) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as RestitutionWorld>::block_suppresses_bounce(&mut *self.w, block)
    }
    fn block_bounce_restitution(&mut self, block: BlockStateId) -> std::result::Result<f32, MeteorError> {
        <MotionWorld<'_, '_, '_> as RestitutionWorld>::block_bounce_restitution(&mut *self.w, block)
    }
    fn air_drag(&mut self) -> std::result::Result<f32, MeteorError> {
        <MotionWorld<'_, '_, '_> as RestitutionWorld>::air_drag(&mut *self.w)
    }
    fn movement_support_position(&mut self) -> std::result::Result<BlockPos, MeteorError> {
        <MotionWorld<'_, '_, '_> as RestitutionWorld>::movement_support_position(&mut *self.w)
    }
    fn bounce_on(&mut self, block: BlockStateId, position: BlockPos, fall_distance: f64, movement: Vec3) -> std::result::Result<Vec3, MeteorError> {
        <MotionWorld<'_, '_, '_> as RestitutionWorld>::bounce_on(&mut *self.w, block, position, fall_distance, movement)
    }
    fn bounce_event(&mut self) -> std::result::Result<(), MeteorError> {
        <MotionWorld<'_, '_, '_> as RestitutionWorld>::bounce_event(&mut *self.w)
    }
    fn mark_position_for_sync(&mut self) {
        <MotionWorld<'_, '_, '_> as RestitutionWorld>::mark_position_for_sync(&mut *self.w)
    }
    fn set_velocity(&mut self, velocity: Vec3) -> std::result::Result<(), MeteorError> {
        <MotionWorld<'_, '_, '_> as RestitutionWorld>::set_velocity(&mut *self.w, velocity)
    }
}

impl EdgeBackoffWorld for Kernel<'_, '_, '_, '_> {
    type Error = MeteorError;
    fn staying_on_ground_surface(&mut self) -> Result<bool> {
        match hooks::clip_at_ledge() {
            Some(clip) => Ok(clip),
            None => EdgeBackoffWorld::staying_on_ground_surface(&mut *self.w),
        }
    }
    fn no_collision(&mut self, bounds: Aabb) -> Result<bool> {
        self.solid(bounds, |k| EdgeBackoffWorld::no_collision(&mut *k.w, bounds))
    }
    fn max_up_step(&mut self) -> std::result::Result<f32, MeteorError> {
        <MotionWorld<'_, '_, '_> as EdgeBackoffWorld>::max_up_step(&mut *self.w)
    }
    fn on_ground(&mut self) -> std::result::Result<bool, MeteorError> {
        <MotionWorld<'_, '_, '_> as EdgeBackoffWorld>::on_ground(&mut *self.w)
    }
}

// ---- the player for Meteor's modules, and its packets

pub fn arm(game: &mut Game<'_>) {
    hooks::arm(game as *mut Game<'_> as *mut (), &GameOps);
}

/// `getAttribute(id).setBaseValue(value)`: the base it had.
fn meteor_base(p: &mut horizon_client::motion::PlayerMotion, id: &str, value: Option<f64>) -> Option<f64> {
    let key = p.attributes.key(id)?;
    let handle = p.attributes.get_instance(Some(key)).ok()??;
    p.attributes
        .edit(&handle, |a, o| {
            let before = a.base_value();
            a.set_base_value(value.unwrap_or(before), o)?;
            Ok(before)
        })
        .ok()
}

fn meteor_game<'a>(ptr: *mut ()) -> &'a mut Game<'a> {
    // SAFETY: the `Game` a mixin was given; it lives as long as its window, and all of this is its thread.
    unsafe { &mut *(ptr as *mut Game<'a>) }
}

struct GameOps;

impl hooks::Ops for GameOps {
    fn host(&self, game: *mut ()) -> *mut dyn mod_api::ClientHost {
        let host: &mut dyn mod_api::ClientHost = meteor_game(game);
        // SAFETY: only the borrow's length changes.
        unsafe { std::mem::transmute::<*mut (dyn mod_api::ClientHost + '_), *mut (dyn mod_api::ClientHost + 'static)>(host) }
    }
    fn body(&self, game: *mut ()) -> Option<hooks::Body> {
        let game = meteor_game(game);
        let using_item = game.using.is_some();
        let instabuild = game.instabuild();
        let (real, on_ground) = game.player.as_ref().map(|p| (p.fall_flying, p.ground.on_ground))?;
        let fall_flying = hooks::gliding(real, on_ground);
        if fall_flying && !real && hooks::recast() {
            game.player.as_mut()?.fall_flying = true;
        }
        let p = game.player.as_ref()?;
        let dry = hooks::dry();
        let touching_water = p.fluids.was_touching_water;
        let [xxa, zza] = p.applied_input;
        let bounds = p.bounds();
        Some(hooks::Body {
            pos: a3(p.position),
            old_pos: a3(p.old_position),
            velocity: a3(p.velocity),
            on_ground: p.ground.on_ground,
            h_collision: p.collision.horizontal,
            v_collision: p.collision.vertical,
            minor_collision: p.collision.minor,
            fall_distance: p.fall_distance,
            yaw: game.yaw,
            pitch: game.pitch,
            zza,
            xxa,
            move_vector: p.move_vector,
            sprinting: p.sprinting,
            shift: p.shift_key_down && !hooks::no_shift(),
            crouching: p.local_crouching,
            swimming: p.swimming,
            fall_flying,
            glider: p.glider,
            flying: p.flying,
            may_fly: p.may_fly,
            fly_speed: p.flying_speed,
            invulnerable: p.invulnerable,
            spectator: p.spectator,
            in_water: touching_water && !dry,
            in_lava: p.is_in_lava() && !dry,
            touching_water,
            under_water: p.is_under_water(),
            in_powder_snow: p.in_powder_snow,
            climbing: p.on_climbable,
            passenger: p.is_passenger,
            jumping: p.jumping,
            using_item,
            destroying: game.remote.as_ref().is_some_and(|r| r.is_destroying),
            dead: p.health.dead_or_dying(),
            width: f64::from(p.dimensions.width),
            height: bounds.max_position().y - bounds.min_position().y,
            eye_height: f64::from(p.dimensions.eye_height),
            tick_count: p.health.tick_count,
            id: game.remote.as_ref().map_or(p.entity_id, |r| r.entity_id),
            mobility_restricted: p.mobility_restricted,
            enough_food: hooks::no_hunger() || p.health.food.has_enough_food(),
            on_fire: p.fire_ticks > 0,
            levitation: p.status.levitation,
            slow_falling: p.status.slow_falling,
            jump_boost: p.status.jump_boost,
            instabuild,
            visually_swimming: p.pose == Pose::Swimming,
        })
    }
    fn set(&self, game: *mut (), set: hooks::Set) {
        use hooks::Set;
        let game = meteor_game(game);
        let Some(p) = game.player.as_mut() else { return };
        match set {
            Set::Velocity(v) => p.velocity = v3(v),
            Set::Position(v) => p.position = v3(v),
            Set::OldPosition(v) => p.old_position = v3(v),
            Set::OnGround(v) => p.ground.on_ground = v,
            Set::FallDistance(v) => p.fall_distance = v,
            Set::Yaw(v) => {
                p.yaw = v;
                game.yaw = v;
            }
            Set::Pitch(v) => {
                p.pitch = v;
                game.pitch = v;
            }
            Set::Sprinting(v) => {
                let _ = p.set_sprinting(v);
            }
            Set::Jumping(v) => p.jumping = v,
            Set::Shift(v) => p.shift_key_down = v,
            Set::Flying(v) => p.flying = v,
            Set::MayFly(v) => p.may_fly = v,
            Set::FlySpeed(v) => p.flying_speed = v,
            Set::FallFlying(v) => p.fall_flying = v,
            Set::Invulnerable(v) => p.invulnerable = v,
            Set::StepHeight(v) => {
                let Some(key) = p.attributes.key("minecraft:step_height") else { return };
                if let Ok(Some(handle)) = p.attributes.get_instance(Some(key)) {
                    let _ = p.attributes.edit(&handle, |a, o| a.set_base_value(v, o));
                }
            }
        }
    }
    fn jump(&self, game: *mut ()) {
        let _ = meteor_jump(meteor_game(game));
    }
    fn no_collision(&self, game: *mut (), b: [f64; 6]) -> bool {
        let bounds = Aabb::new(Vec3::new(b[0], b[1], b[2]), Vec3::new(b[3], b[4], b[5]));
        meteor_world(meteor_game(game), |w| {
            Kernel { w }.solid(bounds, |k| k.w.no_player_collision(bounds)).unwrap_or(true)
        })
        .unwrap_or(true)
    }
    fn attribute(&self, game: *mut (), id: &str) -> f64 {
        meteor_game(game).player.as_ref().and_then(|p| p.attribute(id).ok()).unwrap_or(0.0)
    }
    fn solid(&self, game: *mut (), [x, y, z]: [i32; 3]) -> bool {
        let game = meteor_game(game);
        let state = game.world.block(x, y, z);
        game.res.facts().get(state).legacy_solid
    }
    fn vehicle(&self, game: *mut ()) -> Option<hooks::Vehicle> {
        let game = meteor_game(game);
        let id = game.riding?;
        let size = |b: Aabb| {
            let (lo, hi) = (b.min_position(), b.max_position());
            [lo.x, lo.y, lo.z, hi.x, hi.y, hi.z]
        };
        if let Some(m) = game.mobs.iter().find(|m| m.id == id) {
            return Some(hooks::Vehicle {
                id,
                pos: a3(m.position),
                velocity: a3(m.velocity),
                yaw: m.yaw,
                pitch: m.head_pitch,
                bounds: size(m.bounds()),
                on_ground: m.on_ground,
                in_water: m.fluids.in_water,
                under_water: m.fluids.in_water && m.was_eye_in_water,
                in_lava: m.fluids.in_lava,
                can_sprint: horizon_client::mobs::equine::can_sprint(m.species()),
                local: game.driven_mount().is_some(),
                boat: false,
                strider: m.kind.id.ends_with("strider"),
                flying: m.species() == horizon_client::mobs::Species::HappyGhast,
            });
        }
        if let Some(b) = game.boats.iter().find(|b| b.id == id) {
            return Some(hooks::Vehicle {
                id,
                pos: a3(b.position),
                velocity: a3(b.velocity),
                yaw: b.yaw,
                pitch: b.pitch,
                bounds: size(b.bounds()),
                on_ground: b.on_ground,
                in_water: matches!(b.status, horizon_gameplay::boats::Status::InWater),
                under_water: b.under_water(),
                in_lava: false,
                can_sprint: false,
                local: game.controls_boat(id),
                boat: true,
                strider: false,
                flying: false,
            });
        }
        let c = game.carts.iter().find(|c| c.id == id)?;
        Some(hooks::Vehicle {
            id,
            pos: a3(c.position),
            velocity: a3(c.velocity),
            yaw: c.yaw,
            pitch: c.pitch,
            bounds: size(c.bounds()),
            on_ground: c.on_ground,
            in_water: false,
            under_water: false,
            in_lava: false,
            can_sprint: false,
            local: false,
            boat: false,
            strider: false,
            flying: false,
        })
    }
    fn set_vehicle_velocity(&self, game: *mut (), v: [f64; 3]) {
        let game = meteor_game(game);
        let Some(id) = game.riding else { return };
        if let Some(m) = game.mobs.iter_mut().find(|m| m.id == id) {
            m.velocity = v3(v);
        } else if let Some(i) = game.boats.iter().position(|b| b.id == id) {
            let mut b = game.boats[i].clone();
            b.velocity = v3(v);
            game.store_boat_back(i, b);
        } else if let Some(i) = game.carts.iter().position(|c| c.id == id) {
            game.carts.update(i, |c| c.velocity = v3(v));
        }
    }
    fn typing(&self, game: *mut ()) -> bool {
        meteor_game(game).text_field_focused()
    }
    fn spawn_fake(&self, game: *mut (), name: &str, health: f32, copy_inv: bool) -> Option<u32> {
        super::meteor_player::spawn_fake(meteor_game(game), own_id() as i32, name, health, copy_inv).map(|id| id as u32)
    }
    fn remove_entity(&self, game: *mut (), id: u32) {
        let _ = meteor_game(game).apply_packet(C::RemoveEntities(play::RemoveEntities { ids: vec![id as i32] }));
    }
    fn boost(&self, game: *mut (), flight: u8, sound: bool) -> u32 {
        let game = meteor_game(game);
        let (at, velocity) = game.player.as_ref().map_or((Vec3::ZERO, Vec3::ZERO), |p| (p.position, p.velocity));
        let me = game.remote.as_ref().map(|r| r.entity_id as u32);
        let id = own_id();
        let mut rocket = crate::game::fireworks::Rocket::remote(id, at, velocity);
        // the constructor's `lifetime`
        let mut random = horizon_client::random_source::entity();
        use horizon_core::random::RandomSource;
        rocket.lifetime = 10 * (1 + i32::from(flight)) + random.next_int_bound(6).unwrap_or(0) + random.next_int_bound(7).unwrap_or(0);
        rocket.attached = true;
        rocket.attached_to = me;
        if let (true, Some(me)) = (sound, me) {
            let sound = LevelSound::new("minecraft:entity.firework_rocket.launch", a3(at), 3.0, 1.0).in_source(mod_api::SoundSource::Ambient);
            game.play_bound_sound(sound, me, None);
        }
        game.rockets.push(rocket);
        id
    }
    fn rocket(&self, game: *mut (), id: u32) -> Option<hooks::Rocket> {
        let r = meteor_game(game).rockets.iter().find(|r| r.id == id)?;
        Some(hooks::Rocket { pos: a3(r.position), velocity: a3(r.velocity), life: r.life, lifetime: r.lifetime })
    }
    fn collide(&self, game: *mut (), pos: [f64; 3], movement: [f64; 3]) -> [f64; 3] {
        meteor_world(meteor_game(game), |w| {
            let at = std::mem::replace(&mut w.player.position, v3(pos));
            // `collideBoundingBox` alone never steps up; the player's own collide does
            let step = meteor_base(w.player, "minecraft:step_height", Some(0.0));
            let reach = w.player.bounds().expand_towards(v3(movement));
            let moved = Kernel { w }.solid(reach, |k| EntityMoveWorld::collide(&mut *k.w, v3(movement)));
            meteor_base(w.player, "minecraft:step_height", step);
            w.player.position = at;
            moved.map_or(movement, a3)
        })
        .unwrap_or(movement)
    }
    fn ping(&self, game: *mut ()) -> i32 {
        meteor_game(game).remote.as_ref().and_then(|r| r.tab_players.get(&r.profile)).map_or(0, |t| t.latency)
    }
    fn fov_effect_scale(&self, game: *mut (), set: Option<f64>) -> f64 {
        let file = &mut meteor_game(game).settings.file;
        if let Some(to) = set {
            file.set("fovEffectScale", horizon_client::options_file::V::Double(to));
        }
        file.double("fovEffectScale")
    }
    fn water_evaporates(&self, game: *mut ()) -> bool {
        meteor_game(game).dimension_type().water_evaporates
    }
    fn crosshair(&self, game: *mut ()) -> Option<bool> {
        let game = meteor_game(game);
        if game.crosshair_entity(false).is_some() {
            return Some(true);
        }
        game.pick().map(|_| false)
    }
    fn interact_on(&self, game: *mut ()) -> bool {
        let game = meteor_game(game);
        let swing = game.remote.as_mut().map(|r| std::mem::replace(&mut r.interaction_swing, [false; 2]));
        DRY.set(true);
        let used = game.remote_use_entity(Hand::Main);
        DRY.set(false);
        if let (Some(r), Some(swing)) = (game.remote.as_mut(), swing) {
            r.interaction_swing = swing;
        }
        used
    }
    fn use_without_item(&self, game: *mut (), hit: &mod_api::ClipHit) -> bool {
        let game = meteor_game(game);
        let [x, y, z] = hooks::normal(hit.face);
        let hit = crate::game::Hit { pos: hit.block, face: [x, y, z], point: hit.location, inside: hit.inside };
        let (result, (changes, sounds)) = game.remote_block_reacts(&hit, None);
        if matches!(result, InteractionResult::Pass) {
            return false;
        }
        // `level.setBlock` outside a predicted use: it stays until the server says otherwise
        for (p, state) in changes {
            let pos = [p.x, p.y, p.z];
            if let Some((previous, new)) = game.apply_block_write(pos, state.0 as i32) {
                game.client_block_written(pos, previous, new, true);
            }
        }
        game.predict_use(&(Vec::new(), sounds), 0);
        true
    }
    fn send(&self, game: *mut (), packet: hooks::Out) {
        if let Some(packet) = outgoing(packet, None) {
            meteor_game(game).send(packet);
        }
    }
    fn send_position_soon(&self, game: *mut ()) {
        if let Some(r) = meteor_game(game).remote.as_mut() {
            r.position_sender.request_position();
        }
    }
    fn key_held(&self, game: *mut (), key: usize) -> bool {
        const ACTIONS: [Action; 7] =
            [Action::Forward, Action::Back, Action::Left, Action::Right, Action::Jump, Action::Sneak, Action::Sprint];
        let game = meteor_game(game);
        game.screen == Screen::Playing
            && !game.dialog_open()
            // the use button is a mouse button, which the held keys do not list
            && if key == mod_meteor_client::keys::USE { game.right } else { game.keys.held(ACTIONS[key]) }
    }
}

fn move_flags(m: &hooks::Move) -> u8 {
    u8::from(m.on_ground) | u8::from(m.h_collision) << 1
}

fn view(packet: &S) -> Option<hooks::Out> {
    use hooks::{Move, Out};
    let mv = |pos, rot, flags: u8| Out::Move(Move { pos, rot, on_ground: flags & 1 != 0, h_collision: flags & 2 != 0 });
    Some(match packet {
        S::MovePlayerPosRot(p) => mv(Some([p.x, p.y, p.z]), Some([p.yaw, p.pitch]), p.flags),
        S::MovePlayerPos(p) => mv(Some([p.x, p.y, p.z]), None, p.flags),
        S::MovePlayerRot(p) => mv(None, Some([p.yaw, p.pitch]), p.flags),
        S::MovePlayerStatus(p) => mv(None, None, p.flags),
        S::MoveVehicle(p) => Out::Vehicle { pos: p.position, rot: [p.yaw, p.pitch], on_ground: p.on_ground },
        S::PlayerCommand(p) => Out::Command { id: p.id, action: p.action, data: p.data },
        S::Attack(p) => Out::Attack { id: p.id },
        S::UseItem(p) => Out::UseItem { offhand: p.hand == 1, sequence: p.sequence, rot: [p.yaw, p.pitch] },
        S::UseItemOn(p) => Out::UseItemOn { offhand: p.hand == 1, sequence: p.sequence, pos: p.pos },
        S::SetCarriedItem(p) => Out::Carried { slot: i32::from(p.slot) },
        _ => return None,
    })
}

/// The packet `out` stands for; a use on a block keeps what `of` had beside.
fn outgoing(out: hooks::Out, of: Option<&S>) -> Option<S> {
    use hooks::Out;
    Some(match out {
        Out::Move(m) => {
            let flags = move_flags(&m);
            match (m.pos, m.rot) {
                (Some([x, y, z]), Some([yaw, pitch])) => S::MovePlayerPosRot(play::MovePlayerPosRot { x, y, z, yaw, pitch, flags }),
                (Some([x, y, z]), None) => S::MovePlayerPos(play::MovePlayerPos { x, y, z, flags }),
                (None, Some([yaw, pitch])) => S::MovePlayerRot(play::MovePlayerRot { yaw, pitch, flags }),
                (None, None) => S::MovePlayerStatus(play::MovePlayerStatus { flags }),
            }
        }
        Out::Vehicle { pos, rot, on_ground } => {
            S::MoveVehicle(play::MoveVehicleRequest { position: pos, yaw: rot[0], pitch: rot[1], on_ground })
        }
        Out::Command { id, action, data } => S::PlayerCommand(play::PlayerCommand { id, action, data }),
        Out::Attack { id } => S::Attack(play::Attack { id }),
        Out::UseItem { offhand, sequence, rot } => {
            S::UseItem(play::UseItem { hand: offhand.into(), sequence, yaw: rot[0], pitch: rot[1] })
        }
        Out::UseItemOn { .. } => of?.clone(),
        Out::Carried { slot } => S::SetCarriedItem(play::SetCarriedItem { slot: slot as _ }),
    })
}

/// Ids no server hands out: what only this client has must never take a server entity's place.
fn own_id() -> u32 {
    thread_local! {
        static NEXT: std::cell::Cell<u32> = const { std::cell::Cell::new(0x7000_0000) };
    }
    NEXT.replace(NEXT.get() + 1)
}

/// HEAD of `Game::remote_use_item`.
pub fn on_use_item(hand: Hand) -> std::ops::ControlFlow<bool> {
    hooks::interact_item(hand == Hand::Off).map_or(std::ops::ControlFlow::Continue(()), std::ops::ControlFlow::Break)
}

/// RETURN of `Game::remote_pushes_body`: the loop has no place to skip one entity, so what a fake player
/// added is taken out again, by the same arithmetic.
pub fn on_entity_push(game: &Game<'_>, before_player: bool, mut push: Vec3) -> Vec3 {
    if let (true, Some(p), Some(r)) = (push != Vec3::ZERO, game.player.as_ref(), game.remote.as_ref()) {
        let bounds = p.bounds();
        for m in game.mobs.iter().filter(|m| !hooks::pushes(m.id) && r.ticked_before_player.contains(&m.id) == before_player) {
            if !m.alive() || !m.bounds().intersects(bounds) {
                continue;
            }
            let (x, z) = (m.position.x - p.position.x, m.position.z - p.position.z);
            let far = x.abs().max(z.abs());
            if far < f64::from(0.01_f32) {
                continue;
            }
            let far = far.sqrt();
            let pow = (1.0 / far).min(1.0);
            let part = |v: f64| v / far * pow * f64::from(0.05_f32);
            push = Vec3::new(push.x + part(x), push.y, push.z + part(z));
        }
    }
    let part = hooks::entity_push();
    Vec3::new(push.x * part, push.y, push.z * part)
}

/// RETURN of `Game::mob_hit`.
pub fn on_mob_hit(game: &Game<'_>, hit: Option<(usize, f64, [f64; 3])>) -> Option<(usize, f64, [f64; 3])> {
    hit.filter(|(i, ..)| game.mobs.get(*i).is_none_or(|m| hooks::hits(m.id)))
}

thread_local! {
    /// Nothing is sent: a use that only this client runs.
    static DRY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SENDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static APPLYING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static STATE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static POSITION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// HEAD of `Game::send_play_body`.
pub fn on_send(game: &Game<'_>, packet: &S) -> std::ops::ControlFlow<bool> {
    if DRY.get() {
        return std::ops::ControlFlow::Break(false);
    }
    if SENDING.get() || game.remote.is_none() {
        return std::ops::ControlFlow::Continue(());
    }
    if let S::AcceptTeleportation(p) = packet {
        hooks::teleport_accepted([p.yaw, p.pitch]);
    }
    let Some(before) = view(packet) else { return std::ops::ControlFlow::Continue(()) };
    let mut out = before;
    // `sendPosition` sends one packet: the first move of the state's own
    if let (hooks::Out::Move(m), true) = (before, STATE.get() && game.riding.is_none() && !POSITION.get()) {
        POSITION.set(true);
        let Some(m) = hooks::send_position(m) else { return std::ops::ControlFlow::Break(false) };
        out = hooks::Out::Move(m);
    }
    if !hooks::sending(&mut out) {
        return std::ops::ControlFlow::Break(false);
    }
    let next = if out == before { packet.clone() } else { outgoing(out, Some(packet)).unwrap_or_else(|| packet.clone()) };
    SENDING.set(true);
    let queued = game.send_play_body(next);
    SENDING.set(false);
    if queued {
        hooks::sent(&out);
    }
    std::ops::ControlFlow::Break(queued)
}

/// HEAD of `Game::apply_packet_body`.
pub fn on_receive(game: &mut Game<'_>, packet: &C) -> std::ops::ControlFlow<Result<()>> {
    use hooks::In;
    if APPLYING.replace(false) {
        return std::ops::ControlFlow::Continue(());
    }
    let before = match packet {
        C::PlayerPosition(p) => {
            In::Position { teleport: p.teleport, pos: p.position, delta: p.delta, rot: [p.yaw, p.pitch], relatives: p.relatives }
        }
        C::SetEntityMotion(p) => In::Motion { id: p.id, velocity: p.velocity },
        C::Explode(p) => In::Explode { knockback: p.knockback },
        C::PlayerAbilities(p) => {
            In::Abilities { flags: p.flags, flying_speed: p.flying_speed, walking_speed: p.walking_speed }
        }
        C::BlockChangedAck(p) => In::BlockAck { sequence: p.sequence },
        C::MoveVehicle(p) => In::Vehicle { pos: p.position, rot: [p.yaw, p.pitch] },
        C::EntityEvent(p) => In::EntityEvent { id: p.id, event: p.event },
        _ => return std::ops::ControlFlow::Continue(()),
    };
    let mut now = before;
    if !hooks::received(&mut now) {
        return std::ops::ControlFlow::Break(Ok(()));
    }
    if now == before {
        return std::ops::ControlFlow::Continue(());
    }
    let mut next = packet.clone();
    match (&mut next, now) {
        (C::PlayerPosition(p), In::Position { teleport, pos, delta, rot, relatives }) => {
            p.teleport = teleport;
            p.position = pos;
            p.delta = delta;
            [p.yaw, p.pitch] = rot;
            p.relatives = relatives;
        }
        (C::SetEntityMotion(p), In::Motion { velocity, .. }) => p.velocity = velocity,
        (C::Explode(p), In::Explode { knockback }) => p.knockback = knockback,
        (C::PlayerAbilities(p), In::Abilities { flags, flying_speed, walking_speed }) => {
            p.flags = flags;
            p.flying_speed = flying_speed;
            p.walking_speed = walking_speed;
        }
        _ => return std::ops::ControlFlow::Continue(()),
    }
    APPLYING.set(true);
    std::ops::ControlFlow::Break(game.apply_packet_body(next))
}

/// HEAD of `Game::remote_send_state_body` (`LocalPlayer.sendChanges`): `SendMovementPacketsEvent`
/// around it, and the sneak key LocalPlayerMixin's `isSneaking` adds for the server alone.
pub fn on_send_state(game: &mut Game<'_>, input: u8) -> std::ops::ControlFlow<()> {
    if GLIDE.replace(false) {
        let id = game.remote.as_ref().map_or(0, |r| r.entity_id);
        game.send(S::PlayerCommand(play::PlayerCommand { id, action: hooks::START_FALL_FLYING, data: 0 }));
    }
    if STATE.replace(false) || game.player.is_none() {
        return std::ops::ControlFlow::Continue(());
    }
    hooks::send_movement(true);
    STATE.set(true);
    POSITION.set(false);
    game.remote_send_state_body(if hooks::send_sneaking() || mod_meteor_client::keys::shift_forced() { input | 32 } else { input });
    STATE.set(false);
    hooks::send_movement(false);
    std::ops::ControlFlow::Break(())
}

/// RETURN of `Game::mod_movement_keys`.
pub fn on_keys(game: &Game<'_>, mut keys: Keys) -> Keys {
    let before = [keys.forward, keys.backward, keys.left, keys.right, keys.jump, keys.shift, keys.sprint];
    let mut now = before;
    mod_meteor_client::keys::input(game, &mut now);
    if now[..4] != before[..4] {
        keys.analog = None;
        keys.stick = None;
    }
    [keys.forward, keys.backward, keys.left, keys.right, keys.jump, keys.shift, keys.sprint] = now;
    keys
}

// ---- EntityControl: the vehicle this client moves

type Loop = std::sync::Arc<horizon_world::native_load_context::LoopContext>;
thread_local! {
    static SADDLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static JUMPED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static ROWED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// `jumpRidingScale` itself, while the game holds `getJumpRidingScale`'s changed answer.
    static JUMP_SCALE: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
    /// The client's own context, kept while a driven vehicle moves with a server's: only that one
    /// lets a move be changed (`move_gate::arm_with`).
    static CLIENT_LOOP: std::cell::RefCell<Option<Loop>> = const { std::cell::RefCell::new(None) };
    static SERVER_LOOP: std::cell::RefCell<Option<(Loop, Loop)>> = const { std::cell::RefCell::new(None) };
}

fn drive_begin(game: &mut Game<'_>, entity: hooks::Driven, stuck: [f64; 3]) {
    use horizon_world::native_load_context::LoopSide;
    let client = game.loop_context.clone();
    let server = SERVER_LOOP.with_borrow_mut(|kept| {
        match kept {
            Some((of, server)) if std::sync::Arc::ptr_eq(of, &client) => server.clone(),
            _ => {
                let server = std::sync::Arc::new(game.res.core.item_data.context().captured_loop_context(LoopSide::Server));
                *kept = Some((client.clone(), server.clone()));
                server
            }
        }
    });
    hooks::drive(entity, stuck);
    CLIENT_LOOP.set(Some(client));
    game.loop_context = server;
}
/// Whether the vehicle's yaw is the player's now.
fn drive_end(game: &mut Game<'_>) -> bool {
    let Some(client) = CLIENT_LOOP.take() else { return false };
    game.loop_context = client;
    hooks::driven()
}
/// `isInWater()` of a vehicle whose tick is about to start: a fluid higher than its feet.
fn touches_water(game: &Game<'_>, b: Aabb) -> bool {
    let (lo, hi) = (b.min_position(), b.max_position());
    let range = |a: f64, b: f64| (a + 0.001).floor() as i32..(b - 0.001).ceil() as i32;
    range(lo.x, hi.x).any(|x| {
        range(lo.y, hi.y).any(|y| {
            range(lo.z, hi.z).any(|z| {
                game.fluid_height_of(x, y, z, Some(Fluid::Water)).is_some_and(|(h, _)| f64::from(y) + f64::from(h) > lo.y + 0.001)
            })
        })
    })
}

/// Before `drive_mount` ticks the mount.
pub fn on_mount_tick(game: &mut Game<'_>, m: &Mob) {
    if !entity_control::active() {
        return;
    }
    let entity = hooks::Driven {
        id: m.id,
        kind: m.kind.id.to_string(),
        on_ground: m.on_ground,
        in_water: touches_water(game, m.bounds()),
        flying_vehicle: m.species() == horizon_client::mobs::Species::HappyGhast,
    };
    drive_begin(game, entity, [1.0; 3]);
}
/// After it, before the mount is put back.
pub fn on_mount_ticked(game: &mut Game<'_>, m: &mut Mob) {
    if drive_end(game) {
        m.yaw = game.yaw;
    }
}

/// HEAD of `Game::tick_boat`.
pub fn on_boat(game: &mut Game<'_>, b: &mut Boat, controlled: bool) -> std::ops::ControlFlow<Boat> {
    if !controlled || ROWED.get() || !entity_control::active() {
        return std::ops::ControlFlow::Continue(());
    }
    let mut b = b.clone();
    if entity_control::lock_yaw() {
        [b.input[0], b.input[1]] = [false; 2];
    }
    let stuck = if b.stuck.length_squared() <= 1.0e-7 { [1.0; 3] } else { a3(b.stuck) };
    let entity = hooks::Driven {
        id: b.id,
        kind: b.entity_type(),
        on_ground: b.on_ground,
        in_water: touches_water(game, b.bounds()),
        flying_vehicle: false,
    };
    drive_begin(game, entity, stuck);
    ROWED.set(true);
    let mut b = game.tick_boat(b, controlled);
    ROWED.set(false);
    if drive_end(game) {
        b.yaw = game.yaw;
    }
    std::ops::ControlFlow::Break(b)
}

/// `MobMixin.isSaddled` around one question about mob `i`.
fn with_saddle<R>(game: &mut Game<'_>, id: Option<u32>, ask: impl FnOnce(&mut Game<'_>) -> R) -> R {
    let bare = game.mobs.iter_mut().find(|m| Some(m.id) == id && !m.extra.saddled());
    let bare = bare.map(|m| m.extra.set_saddled(true)).is_some();
    SADDLED.set(true);
    let r = ask(game);
    SADDLED.set(false);
    if bare {
        game.mobs.iter_mut().filter(|m| Some(m.id) == id).for_each(|m| m.extra.set_saddled(false));
    }
    r
}
/// HEAD of `Game::remote_ride`.
pub fn on_ride(game: &mut Game<'_>, keys: Keys, window: i32) -> std::ops::ControlFlow<Result<bool>> {
    if SADDLED.get() || !entity_control::spoof_saddle() {
        return std::ops::ControlFlow::Continue(());
    }
    std::ops::ControlFlow::Break(with_saddle(game, game.riding, |game| game.remote_ride(keys, window)))
}
/// HEAD of `Game::remote_mob_takes` and `Game::remote_mob_would_take`.
pub fn on_mob_takes(game: &mut Game<'_>, i: usize, hand: Hand, act: bool) -> std::ops::ControlFlow<bool> {
    if SADDLED.get() || !entity_control::spoof_saddle() {
        return std::ops::ControlFlow::Continue(());
    }
    let id = game.mobs.get(i).map(|m| m.id);
    std::ops::ControlFlow::Break(with_saddle(game, id, |game| {
        if act { game.remote_mob_takes(i, hand) } else { game.remote_mob_would_take(i, hand) }
    }))
}
/// HEAD of `Game::drives`.
pub fn on_drives(game: &Game<'_>, m: &Mob) -> std::ops::ControlFlow<bool> {
    if game.riding != Some(m.id) || m.extra.saddled() || !entity_control::spoof_saddle() {
        return std::ops::ControlFlow::Continue(());
    }
    let mut saddled = m.clone();
    saddled.extra.set_saddled(true);
    std::ops::ControlFlow::Break(game.drives(&saddled))
}
/// HEAD of `Game::jumpable_mount_id` (`LocalPlayer.jumpableVehicle`).
pub fn on_jumpable(game: &Game<'_>) -> std::ops::ControlFlow<Option<u32>> {
    let Some(m) = game.mount_index().map(|i| &game.mobs[i]) else { return std::ops::ControlFlow::Continue(()) };
    if entity_control::cancel_jump(&m.kind.id) {
        return std::ops::ControlFlow::Break(None);
    }
    if m.extra.saddled() || !entity_control::spoof_saddle() {
        return std::ops::ControlFlow::Continue(());
    }
    let first = game.remote.as_ref().is_none_or(|r| r.first_passenger);
    let refuses = horizon_client::mobs::camel::is_camel(m.species()) && horizon_client::mobs::camel::refuse_to_move(m);
    std::ops::ControlFlow::Break((first && Game::jumps(m.species()) && !refuses).then_some(m.id))
}
/// HEAD of `Game::charge_mount_jump` (`LocalPlayer.aiStep`): `jumpableVehicle` and `getJumpRidingScale`.
pub fn on_charge(game: &mut Game<'_>, i: usize, keys: Keys) -> std::ops::ControlFlow<f32> {
    if JUMPED.get() {
        return std::ops::ControlFlow::Continue(());
    }
    if let Some(scale) = JUMP_SCALE.take() {
        game.mount.jump_scale = scale;
    }
    if entity_control::cancel_jump(&game.mobs[i].kind.id) {
        game.mount.jump_scale = 0.0;
        game.mount.was_jumping = keys.jump;
        return std::ops::ControlFlow::Break(0.0);
    }
    if !entity_control::max_jump() {
        return std::ops::ControlFlow::Continue(());
    }
    JUMPED.set(true);
    let jump = game.charge_mount_jump(i, keys);
    JUMPED.set(false);
    JUMP_SCALE.set(Some(game.mount.jump_scale));
    game.mount.jump_scale = 1.0;
    std::ops::ControlFlow::Break(if jump > 0.0 { horizon_client::mobs::equine::jump_pending_scale(100) } else { jump })
}
