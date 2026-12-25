//! Movement events and `mc.player`'s movement state. The kernel in `native/motion.rs` (compiled inside
//! the game) runs the player's tick with Meteor's mixins in it and asks the functions of the second
//! half here; [`me`] is the player for modules, good in every event (the game is one thread).
use crate::module::Behaviour;
use crate::modules;
use mod_api::{BlockMetadata, ClientHost, ClipBlock, ClipFluid, ClipHit, HostBlockStates};
use crate::modules::movement::{elytra_fly, entity_control, flight, jesus, no_fall, no_slow, scaffold, slippy, sneak, sprint, trident_boost, velocity};
pub use crate::modules::movement::entity_control::Driven;
use std::cell::{Cell, RefCell};

/// What of `mc.player` moves; a copy, read again with [`Me::body`] after a change.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub pos: [f64; 3],
    /// `xo`, `yo`, `zo`.
    pub old_pos: [f64; 3],
    pub velocity: [f64; 3],
    pub on_ground: bool,
    pub h_collision: bool,
    pub v_collision: bool,
    pub minor_collision: bool,
    pub fall_distance: f64,
    pub yaw: f32,
    pub pitch: f32,
    /// `zza` / `xxa`.
    pub zza: f32,
    pub xxa: f32,
    /// `input.getMoveVector()`: left, forward.
    pub move_vector: [f32; 2],
    pub sprinting: bool,
    /// `isShiftKeyDown()`.
    pub shift: bool,
    pub crouching: bool,
    pub swimming: bool,
    pub fall_flying: bool,
    pub flying: bool,
    pub may_fly: bool,
    pub fly_speed: f32,
    pub invulnerable: bool,
    pub spectator: bool,
    /// `isInWater()` / `isInLava()` as Meteor's EntityMixin leaves them.
    pub in_water: bool,
    pub in_lava: bool,
    /// `updateFluidInteraction`'s own answer, whatever Flight and NoSlow say.
    pub touching_water: bool,
    pub under_water: bool,
    pub in_powder_snow: bool,
    /// Player.onClimbable(), at the last move.
    pub climbing: bool,
    pub passenger: bool,
    pub jumping: bool,
    pub using_item: bool,
    /// `mc.gameMode.isDestroying()`.
    pub destroying: bool,
    pub dead: bool,
    pub width: f64,
    pub height: f64,
    pub eye_height: f64,
    pub tick_count: i32,
    pub id: i32,
    /// `mobilityRestricted`, `getFoodData().hasEnoughFood()`.
    pub mobility_restricted: bool,
    pub enough_food: bool,
    pub on_fire: bool,
    pub levitation: Option<i32>,
    /// `canGlideUsing` for what is worn.
    pub glider: bool,
    pub slow_falling: bool,
    pub jump_boost: Option<i32>,
    /// `getAbilities().instabuild`.
    pub instabuild: bool,
    /// `isVisuallySwimming()`: the pose, crawling too.
    pub visually_swimming: bool,
}

/// What of `mc.player.getVehicle()` moves.
#[derive(Clone, Copy, Debug)]
pub struct Vehicle {
    pub id: u32,
    pub pos: [f64; 3],
    pub velocity: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub bounds: [f64; 6],
    pub on_ground: bool,
    pub in_water: bool,
    pub under_water: bool,
    pub in_lava: bool,
    /// `canSprint()`, `isLocalInstanceAuthoritative()`.
    pub can_sprint: bool,
    pub local: bool,
    pub boat: bool,
    pub strider: bool,
    /// `isFlyingVehicle()`.
    pub flying: bool,
}

/// A fluid state that is not empty.
#[derive(Clone, Copy, Debug)]
pub struct Fluid {
    /// Water or flowing water, else lava.
    pub water: bool,
    pub source: bool,
}

impl Body {
    /// `getBoundingBox()`: min x y z, max x y z.
    pub fn bounds(&self) -> [f64; 6] {
        let w = f64::from(self.width as f32 / 2.0);
        let [x, y, z] = self.pos;
        [x - w, y, z - w, x + w, y + self.height, z + w]
    }
    pub fn block_pos(&self) -> [i32; 3] {
        self.pos.map(|v| v.floor() as i32)
    }
    pub fn eye(&self) -> [f64; 3] {
        [self.pos[0], self.pos[1] + self.eye_height, self.pos[2]]
    }
    /// `PlayerUtils.isMoving()`.
    pub fn is_moving(&self) -> bool {
        self.zza != 0.0 || self.xxa != 0.0
    }
}

pub fn moved(b: [f64; 6], by: [f64; 3]) -> [f64; 6] {
    [b[0] + by[0], b[1] + by[1], b[2] + by[2], b[3] + by[0], b[4] + by[1], b[5] + by[2]]
}

/// `FireworkRocketEntity` as this client moves it.
#[derive(Clone, Copy, Debug)]
pub struct Rocket {
    pub pos: [f64; 3],
    pub velocity: [f64; 3],
    pub life: i32,
    pub lifetime: i32,
}

/// A setter of `mc.player`.
#[derive(Clone, Copy, Debug)]
pub enum Set {
    Velocity([f64; 3]),
    Position([f64; 3]),
    /// `xo`, `yo`, `zo`.
    OldPosition([f64; 3]),
    OnGround(bool),
    FallDistance(f64),
    Yaw(f32),
    Pitch(f32),
    Sprinting(bool),
    Jumping(bool),
    Shift(bool),
    Flying(bool),
    MayFly(bool),
    FlySpeed(f32),
    FallFlying(bool),
    Invulnerable(bool),
    /// `Attributes.STEP_HEIGHT` base value.
    StepHeight(f64),
}

/// `ServerboundMovePlayerPacket`: its class is told by which parts it has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub pos: Option<[f64; 3]>,
    pub rot: Option<[f32; 2]>,
    pub on_ground: bool,
    pub h_collision: bool,
}

/// The packets movement modules send, change or hold back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Out {
    Move(Move),
    Vehicle { pos: [f64; 3], rot: [f32; 2], on_ground: bool },
    /// `ServerboundPlayerCommandPacket`: 1 start and 2 stop sprinting, 6 start fall flying.
    Command { id: i32, action: i32, data: i32 },
    Attack { id: i32 },
    UseItem { offhand: bool, sequence: i32, rot: [f32; 2] },
    UseItemOn { offhand: bool, sequence: i32, pos: [i32; 3] },
    /// `ServerboundSetCarriedItemPacket`.
    Carried { slot: i32 },
}

pub const START_SPRINTING: i32 = 1;
pub const STOP_SPRINTING: i32 = 2;
pub const START_RIDING_JUMP: i32 = 3;
pub const START_FALL_FLYING: i32 = 6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum In {
    /// `ClientboundPlayerPositionPacket`; `relatives` bit 3 is the yaw, 4 the pitch.
    Position { teleport: i32, pos: [f64; 3], delta: [f64; 3], rot: [f32; 2], relatives: i32 },
    Motion { id: i32, velocity: [f64; 3] },
    Explode { knockback: Option<[f64; 3]> },
    Abilities { flags: i8, flying_speed: f32, walking_speed: f32 },
    BlockAck { sequence: i32 },
    Vehicle { pos: [f64; 3], rot: [f32; 2] },
    EntityEvent { id: i32, event: i8 },
}

/// The game's side, `native/motion.rs`.
pub trait Ops: Sync {
    fn host(&self, game: *mut ()) -> *mut dyn ClientHost;
    fn body(&self, game: *mut ()) -> Option<Body>;
    fn set(&self, game: *mut (), set: Set);
    fn jump(&self, game: *mut ());
    fn no_collision(&self, game: *mut (), bounds: [f64; 6]) -> bool;
    fn attribute(&self, game: *mut (), id: &str) -> f64;
    /// `isSolid()` of the state at a position.
    fn solid(&self, game: *mut (), pos: [i32; 3]) -> bool;
    fn vehicle(&self, game: *mut ()) -> Option<Vehicle>;
    fn set_vehicle_velocity(&self, game: *mut (), velocity: [f64; 3]);
    /// Whether what is typed goes to a text field of the open screen.
    fn typing(&self, game: *mut ()) -> bool;
    /// A player that only this client has, where `mc.player` stands: its id.
    fn spawn_fake(&self, game: *mut (), name: &str, health: f32, copy_inv: bool) -> Option<u32>;
    /// `mc.level.removeEntity(id, DISCARDED)`.
    fn remove_entity(&self, game: *mut (), id: u32);
    /// A firework rocket on the player that only this client has: its id.
    fn boost(&self, game: *mut (), flight: u8, sound: bool) -> u32;
    fn rocket(&self, game: *mut (), id: u32) -> Option<Rocket>;
    /// `Entity.collideBoundingBox` of the player standing at `pos`, without a step up.
    fn collide(&self, game: *mut (), pos: [f64; 3], movement: [f64; 3]) -> [f64; 3];
    /// `PlayerUtils.getPing()`.
    fn ping(&self, game: *mut ()) -> i32;
    /// `options.fovEffectScale`: set first when given.
    fn fov_effect_scale(&self, game: *mut (), set: Option<f64>) -> f64;
    /// The dimension's `WATER_EVAPORATES`.
    fn water_evaporates(&self, game: *mut ()) -> bool;
    /// `mc.hitResult`: `Some(true)` an entity, `Some(false)` a block.
    fn crosshair(&self, game: *mut ()) -> Option<bool>;
    /// `player.interactOn(crosshair entity, MAIN_HAND)` without a packet: whether it is not PASS.
    fn interact_on(&self, game: *mut ()) -> bool;
    /// `state.useWithoutItem(level, player, hit)` on this client: whether it is not PASS.
    fn use_without_item(&self, game: *mut (), hit: &ClipHit) -> bool;
    fn send(&self, game: *mut (), packet: Out);
    fn send_position_soon(&self, game: *mut ());
    /// A key of [`crate::keys::KEYS`], as the keyboard and mouse hold it.
    fn key_held(&self, game: *mut (), key: usize) -> bool;
}

thread_local! {
    static GAME: Cell<Option<(*mut (), &'static dyn Ops)>> = const { Cell::new(None) };
    /// `getAbilities().getWalkingSpeed()`, which only the server changes.
    static WALK: Cell<f32> = const { Cell::new(0.1) };
    /// The event's movement is the player's own `deltaMovement` object.
    static SHARED: Cell<bool> = const { Cell::new(false) };
}

/// From the HEAD of each client tick, with the `Game`.
pub fn arm(game: *mut (), ops: &'static dyn Ops) {
    GAME.set(Some((game, ops)));
}

/// `Direction.getStepX()` and the others.
pub fn normal(face: mod_api::BlockFace) -> [i32; 3] {
    use mod_api::BlockFace::*;
    match face {
        Down => [0, -1, 0],
        Up => [0, 1, 0],
        North => [0, 0, -1],
        South => [0, 0, 1],
        West => [-1, 0, 0],
        East => [1, 0, 0],
        #[allow(unreachable_patterns)]
        _ => [0; 3],
    }
}

/// `Vec3.directionFromRotation(pitch, yaw)`, with the game's sine table's precision left out.
pub fn look(yaw: f32, pitch: f32) -> [f64; 3] {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
}

/// The block positions a box touches (`BlockPos.betweenClosed(AABB)`).
pub fn cells(b: [f64; 6]) -> impl Iterator<Item = [i32; 3]> {
    let c = b.map(|v| v.floor() as i32);
    (c[1]..=c[4]).flat_map(move |y| (c[2]..=c[5]).flat_map(move |z| (c[0]..=c[3]).map(move |x| [x, y, z])))
}

/// `isAir()`.
pub fn is_air(block: &str) -> bool {
    matches!(block, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

/// `Mth.sin` / `Mth.cos`: a table of 65536.
fn mth(angle: f64, quarter: i64) -> f32 {
    let i = ((angle * 10430.378350470453 + (quarter * 16384) as f64) as i64) & 65535;
    (i as f64 * std::f64::consts::TAU / 65536.0).sin() as f32
}

/// `Vec3.directionFromRotation(0, yaw)`: x and z.
pub fn direction(yaw: f32) -> [f64; 2] {
    let a = f64::from(-yaw * (std::f32::consts::PI / 180.0) - std::f32::consts::PI);
    [f64::from(-mth(a, 0)), f64::from(-mth(a, 1))]
}

/// `PlayerUtils.getHorizontalVelocity`: the keys' way at so many blocks a second.
pub fn horizontal_velocity(me: Me, bps: f64) -> [f64; 2] {
    let host = me.host();
    let yaw = if crate::pathing::is_pathing(host) { crate::pathing::target_yaw(host) } else { me.body().yaw };
    let (forward, right) = (direction(yaw), direction(yaw + 90.0));
    let [up, down, left, right_key] = crate::keys::pressed();
    let (mut x, mut z) = (0.0, 0.0);
    let mut add = |on: bool, d: [f64; 2], sign: f64| {
        if on {
            x += sign * (d[0] / 20.0 * bps);
            z += sign * (d[1] / 20.0 * bps);
        }
    };
    add(up, forward, 1.0);
    add(down, forward, -1.0);
    add(right_key, right, 1.0);
    add(left, right, -1.0);
    if (up || down) && (left || right_key) {
        let diagonal = 1.0 / 2.0_f64.sqrt();
        (x, z) = (x * diagonal, z * diagonal);
    }
    [x, z]
}

#[derive(Clone, Copy)]
pub struct Me(*mut (), &'static dyn Ops);

/// `mc.player`, while there is one.
pub fn me() -> Option<Me> {
    let (game, ops) = GAME.get()?;
    ops.body(game).map(|_| Me(game, ops))
}

/// `mc.options.keyUse.isDown()`, also for what [`body`] itself asks.
pub fn use_down() -> bool {
    GAME.get().is_some_and(|(game, ops)| ops.key_held(game, crate::keys::USE))
}

thread_local! {
    static TAGGED: Cell<bool> = const { Cell::new(false) };
}
/// `meteor$setTag(1337)` on the movement packets `send` sends: NoFall leaves them alone.
pub fn tagged<R>(send: impl FnOnce() -> R) -> R {
    TAGGED.set(true);
    let r = send();
    TAGGED.set(false);
    r
}
pub fn is_tagged() -> bool {
    TAGGED.get()
}

/// `mc.player`'s state in one read.
pub fn body() -> Option<Body> {
    let (game, ops) = GAME.get()?;
    ops.body(game)
}

impl Me {
    pub fn host(self) -> &'static mut dyn ClientHost {
        // SAFETY: the game outlives every event it posts.
        unsafe { &mut *self.1.host(self.0) }
    }
    pub fn body(self) -> Body {
        self.1.body(self.0).expect("a player")
    }
    pub fn set(self, set: Set) {
        if matches!(set, Set::Velocity(_)) {
            SHARED.set(false);
        }
        self.1.set(self.0, set);
    }
    pub fn velocity(self) -> [f64; 3] {
        self.body().velocity
    }
    /// `setDeltaMovement`.
    pub fn set_velocity(self, x: f64, y: f64, z: f64) {
        self.set(Set::Velocity([x, y, z]));
    }
    /// `IVec3.setXZ` / `setY` on `getDeltaMovement()`: the vector itself changes.
    pub fn set_velocity_xz(self, x: f64, z: f64) {
        let v = self.velocity();
        self.1.set(self.0, Set::Velocity([x, v[1], z]));
    }
    pub fn set_velocity_y(self, y: f64) {
        let v = self.velocity();
        self.1.set(self.0, Set::Velocity([v[0], y, v[2]]));
    }
    pub fn set_pos(self, x: f64, y: f64, z: f64) {
        self.set(Set::Position([x, y, z]));
    }
    /// `jumpFromGround()`.
    pub fn jump(self) {
        SHARED.set(false);
        self.1.jump(self.0);
    }
    /// `mc.level.noCollision(mc.player, box)`.
    pub fn no_collision(self, bounds: [f64; 6]) -> bool {
        self.1.no_collision(self.0, bounds)
    }
    pub fn vehicle(self) -> Option<Vehicle> {
        self.1.vehicle(self.0)
    }
    pub fn set_vehicle_velocity(self, velocity: [f64; 3]) {
        self.1.set_vehicle_velocity(self.0, velocity);
    }
    pub fn spawn_fake(self, name: &str, health: f32, copy_inv: bool) -> Option<u32> {
        self.1.spawn_fake(self.0, name, health, copy_inv)
    }
    pub fn remove_entity(self, id: u32) {
        self.1.remove_entity(self.0, id);
    }
    pub fn boost(self, flight: u8, sound: bool) -> u32 {
        self.1.boost(self.0, flight, sound)
    }
    pub fn rocket(self, id: u32) -> Option<Rocket> {
        self.1.rocket(self.0, id)
    }
    pub fn collide(self, pos: [f64; 3], movement: [f64; 3]) -> [f64; 3] {
        self.1.collide(self.0, pos, movement)
    }
    pub fn ping(self) -> i32 {
        self.1.ping(self.0)
    }
    pub fn fov_effect_scale(self) -> f64 {
        self.1.fov_effect_scale(self.0, None)
    }
    pub fn set_fov_effect_scale(self, to: f64) {
        self.1.fov_effect_scale(self.0, Some(to));
    }
    pub fn water_evaporates(self) -> bool {
        self.1.water_evaporates(self.0)
    }
    pub fn crosshair(self) -> Option<bool> {
        self.1.crosshair(self.0)
    }
    pub fn interact_on(self) -> bool {
        self.1.interact_on(self.0)
    }
    pub fn use_without_item(self, hit: &ClipHit) -> bool {
        self.1.use_without_item(self.0, hit)
    }
    /// `getItemBySlot(CHEST).has(DataComponents.GLIDER)`.
    pub fn wears_glider(self) -> bool {
        let host = self.host();
        crate::utils::me(host)
            .and_then(|e| crate::mobs::equipment(host, e, mod_api::EquipmentSlot::Chest))
            .is_some_and(|s| crate::inv::component(host, &s, "minecraft:glider").is_some())
    }
    /// `block.hasCollision`: the property of the block, not of the state.
    pub fn has_collision(self, pos: [i32; 3]) -> bool {
        let Some(state) = self.state(pos) else { return false };
        let states = self.host().block_states();
        let solid = |s| match states.collision(s) {
            Some(mod_api::StateCollision::Fixed(b) | mod_api::StateCollision::Contextual(b)) => !b.is_empty(),
            Some(mod_api::StateCollision::Positional) => true,
            _ => false,
        };
        solid(state)
            || matches!(self.block(pos).as_str(), "minecraft:powder_snow" | "minecraft:light")
            || states.states_of(state.block()).is_some_and(|r| r.iter().any(solid))
    }
    pub fn typing(self) -> bool {
        self.1.typing(self.0)
    }
    /// `mc.level.getBlockState(pos)`.
    pub fn state(self, pos: [i32; 3]) -> Option<mod_api::BlockState> {
        self.host().client_session().client_level()?.block_state(self.host(), pos)
    }
    /// The block's id; empty where nothing is loaded.
    pub fn block(self, pos: [i32; 3]) -> String {
        self.state(pos)
            .and_then(|s| self.host().block_states().name(s.block()).ok().map(str::to_owned))
            .unwrap_or_default()
    }
    /// The state's own collision boxes.
    pub fn collision(self, pos: [i32; 3]) -> Vec<[f64; 6]> {
        self.state(pos).map(|s| crate::interact::collision_boxes(self.host(), s)).unwrap_or_default()
    }
    /// The state's property as the block state files spell it.
    pub fn property(self, pos: [i32; 3], key: &str) -> Option<String> {
        self.state(pos)?.property(&self.host().block_states(), key).ok().flatten().map(str::to_owned)
    }
    pub fn fluid(self, pos: [i32; 3]) -> Option<Fluid> {
        let f = self.host().state_fluid_state(self.state(pos)?).filter(|f| f.amount > 0)?;
        let lava = matches!(self.block(pos).as_str(), "minecraft:lava" | "minecraft:lava_cauldron");
        Some(Fluid { water: !lava, source: f.source })
    }
    /// The amplifier and the ticks left of an effect the player has.
    pub fn effect(self, id: &str) -> Option<(i32, i32)> {
        let host = self.host();
        let e = host.living(crate::utils::player_entity(host)?)?.effect(host, host.effect_key(id)?)?;
        Some((e.amplifier, e.duration))
    }
    /// `EntityUtils.isOnAir` of an entity with these bounds.
    pub fn on_air(self, b: [f64; 6]) -> bool {
        let g = 0.0625;
        cells([b[0] - g, b[1] - g - 0.55, b[2] - g, b[3] + g, b[4] + g, b[5] + g]).all(|at| is_air(&self.block(at)))
    }
    /// `mc.level.clip(..)`, `None` for a miss.
    pub fn clip(self, from: [f64; 3], to: [f64; 3], blocks: ClipBlock, fluids: ClipFluid) -> Option<ClipHit> {
        self.host().client_session().client_level()?.clip(self.host(), from, to, blocks, fluids).filter(|h| !h.miss)
    }
    /// The MOTION_BLOCKING heightmap's first free block at or below the player's own, `None` when the
    /// column has something above.
    pub fn surface(self) -> Option<i32> {
        let host = self.host();
        let (bottom, height) = host.client_session().client_level()?.height(host)?;
        let [x, y, z] = self.body().block_pos();
        let blocking = |y: i32| {
            let at = [x, y, z];
            let Some(state) = self.state(at) else { return false };
            host.state_fluid_state(state).is_some_and(|f| f.amount > 0)
                || self.1.solid(self.0, at) && !matches!(self.block(at).as_str(), "minecraft:cobweb" | "minecraft:bamboo_sapling")
        };
        if (y..bottom + height).rev().any(blocking) {
            return None;
        }
        Some((bottom..y).rev().find(|y| blocking(*y)).map_or(bottom, |y| y + 1))
    }
    /// `mc.level.getMinY()`.
    pub fn min_y(self) -> i32 {
        self.host().client_session().client_level().and_then(|l| l.height(self.host())).map_or(-64, |h| h.0)
    }
    /// `mc.level.hasChunk(x, z)`.
    pub fn has_chunk(self, x: i32, z: i32) -> bool {
        let y = self.min_y();
        self.state([x * 16, y, z * 16]).is_some()
    }
    /// `mc.level.getBlockCollisions(mc.player, box)` finds one.
    pub fn hits_blocks(self, bounds: [f64; 6]) -> bool {
        self.host().client_session().client_level().and_then(|l| l.has_collisions(self.host(), bounds)).unwrap_or(false)
    }
    pub fn attribute(self, id: &str) -> f64 {
        self.1.attribute(self.0, id)
    }
    /// `mc.getConnection().send(packet)`: other modules' packet events see it.
    pub fn send(self, packet: Out) {
        self.1.send(self.0, packet);
    }
    pub fn send_move(self, pos: Option<[f64; 3]>, rot: Option<[f32; 2]>, on_ground: bool, h_collision: bool) {
        self.send(Out::Move(Move { pos, rot, on_ground, h_collision }));
    }
    pub fn command(self, action: i32) {
        self.send(Out::Command { id: self.body().id, action, data: 0 });
    }
    /// `positionReminder = 20`: the next tick sends the position whether it changed or not.
    pub fn send_position_soon(self) {
        self.1.send_position_soon(self.0);
    }
    pub fn key_held(self, key: usize) -> bool {
        self.1.key_held(self.0, key)
    }
}

/// `PlayerMoveEvent` (always `MoverType.SELF`): the vector vanilla is about to move the player by.
/// It is the player's own `deltaMovement` until a module replaces that with a new one.
pub struct PlayerMove {
    pub movement: [f64; 3],
}

impl PlayerMove {
    pub fn set(&mut self, me: Me, movement: [f64; 3]) {
        self.movement = movement;
        if SHARED.get() {
            me.1.set(me.0, Set::Velocity(movement));
        }
    }
    pub fn set_xz(&mut self, me: Me, x: f64, z: f64) {
        self.set(me, [x, self.movement[1], z]);
    }
    /// After a change to the player's velocity in the event: the movement may be that same vector.
    pub fn follow(&mut self, me: Me) {
        if SHARED.get() {
            self.movement = me.velocity();
        }
    }
    pub fn set_y(&mut self, me: Me, y: f64) {
        self.set(me, [self.movement[0], y, self.movement[2]]);
    }
}

/// `LivingEntity.jumpFromGround`'s numbers after LivingEntityMixin and EntityMixin.
pub struct Jump {
    pub multiplier: f32,
    pub threshold: f32,
    pub yaw: f32,
    pub sprinting: bool,
}

// ---- posted by the game's side

fn post(mut f: impl FnMut(&crate::module::Module, &mut dyn Behaviour, Me)) {
    if let Some(me) = me() {
        modules::each_active(|m, b| f(m, b, me));
    }
}

/// Whether the player's tick needs Meteor's mixins: a movement module is on.
pub fn needed() -> bool {
    elytra_fly::listening() || modules::world::collisions::listening() || modules::active().iter().any(|m| {
        m.info.category == crate::module::Category::Movement || m.behaviour.try_borrow().is_ok_and(|b| b.moves_player())
    })
}

pub fn player_move(movement: [f64; 3], shared: bool) -> [f64; 3] {
    let mut e = PlayerMove { movement };
    SHARED.set(shared);
    post(|m, b, me| b.player_move(m, me, &mut e));
    if let Some(me) = me().filter(|_| elytra_fly::listening()) {
        elytra_fly::on_player_move(me);
    }
    SHARED.set(false);
    e.movement
}

thread_local! {
    static FILTERS: RefCell<Vec<fn(&Out) -> bool>> = const { RefCell::new(Vec::new()) };
}

/// A `PacketEvent.Send` handler of another mod that also hears what is sent from inside its own module's
/// events, when [`Behaviour::packet_sending`] of that module is not called. False cancels the packet.
pub fn filter_sending(filter: fn(&Out) -> bool) {
    FILTERS.with_borrow_mut(|all| {
        if !all.iter().any(|f| std::ptr::fn_addr_eq(*f, filter)) {
            all.push(filter);
        }
    });
}

/// `PacketEvent.Send`: false cancels it.
pub fn sending(packet: &mut Out) -> bool {
    no_fall::note_use(packet);
    if !FILTERS.with_borrow(Clone::clone).iter().all(|f| f(packet)) {
        return false;
    }
    let mut go = true;
    post(|m, b, me| {
        if go && !b.packet_sending(m, me, packet) {
            go = false;
        }
    });
    go
}

/// The move the game itself is about to send (`LocalPlayer.sendPosition`), for a mixin on that call.
pub fn send_position(packet: Move) -> Option<Move> {
    let Some(me) = me() else { return Some(packet) };
    crate::listeners::all().iter().filter_map(|l| l.send_position).try_fold(packet, |p, f| f(me, p))
}

/// `PacketEvent.Sent`.
pub fn sent(packet: &Out) {
    if let Some(me) = me() {
        crate::listeners::all().iter().filter_map(|l| l.sent).for_each(|f| f(me, packet));
    }
    post(|m, b, me| b.packet_sent(m, me, packet));
}

/// The answer to a teleport, which tells the server the look without a move packet.
pub fn teleport_accepted(rot: [f32; 2]) {
    if let Some(me) = me() {
        crate::listeners::all().iter().filter_map(|l| l.teleport_accepted).for_each(|f| f(me, rot));
    }
}

/// `PacketEvent.Receive`: false cancels it.
pub fn received(packet: &mut In) -> bool {
    if let In::Abilities { walking_speed, .. } = packet {
        WALK.set(*walking_speed);
    }
    let mut go = true;
    post(|m, b, me| {
        if go && !b.packet_received(m, me, packet) {
            go = false;
        }
    });
    go
}

/// `InteractItemEvent`: `Some(consumes)` is the answer in place of the item's use.
pub fn interact_item(offhand: bool) -> Option<bool> {
    let mut answer = None;
    post(|m, b, me| b.use_item_event(m, me, offhand, &mut answer));
    answer
}

/// `SendMovementPacketsEvent.Pre` / `Post`.
pub fn send_movement(pre: bool) {
    if let Some(me) = me() {
        crate::listeners::all().iter().filter_map(|l| l.send_movement).for_each(|f| f(me, pre));
    }
    post(|m, b, me| if pre { b.send_movement_pre(m, me) } else { b.send_movement_post(m, me) });
}

/// `ClipAtLedgeEvent`.
pub fn clip_at_ledge() -> Option<bool> {
    let mut clip = None;
    post(|m, b, me| b.clip_at_ledge(m, me, &mut clip));
    clip
}

/// `CanWalkOnFluidEvent`; `fluid` is the id of the fluid at the feet.
pub fn walk_on_fluid(fluid: &str) -> bool {
    let mut walk = false;
    post(|m, b, me| b.walk_on_fluid(m, me, fluid, &mut walk));
    walk
}

/// `CollisionShapeEvent`: boxes that are solid beside the blocks' own shapes, within `min`..`max`.
pub fn solid_shapes(min: [f64; 3], max: [f64; 3]) -> Vec<[f64; 6]> {
    let mut out = Vec::new();
    post(|m, b, me| b.solid_shapes(m, me, min, max, &mut out));
    out
}

/// `JumpVelocityMultiplierEvent` and the jump mixins.
pub fn jump(yaw: f32, sprinting: bool, xxa: f32, zza: f32) -> Jump {
    let mut j = Jump { multiplier: 1.0, threshold: 1.0e-5, yaw, sprinting };
    post(|m, b, _| b.jump_velocity(m, &mut j.multiplier));
    if modules::get("high-jump").is_some_and(|m| m.is_active()) {
        j.threshold = -1.0;
    }
    if rage_sprint() {
        let sign = |v: f32| if v == 0.0 { 0.0 } else { v.signum() };
        let forward = sign(zza);
        let mut strafe = 90.0 * sign(xxa);
        if forward != 0.0 {
            strafe *= forward * 0.5;
        }
        j.yaw -= strafe;
        if forward < 0.0 {
            j.yaw -= 180.0;
        }
        j.sprinting = sprinting && (zza.abs() > 1.0e-5 || xxa.abs() > 1.0e-5);
    }
    j
}

fn active(name: &str) -> bool {
    modules::get(name).is_some_and(|m| m.is_active())
}

// ---- asked by the kernel where a mixin asks a module

/// Flight or NoSlow's fluid-drag: `isInWater()` and `isInLava()` say no.
pub fn dry() -> bool {
    active("flight") || no_slow::fluid_drag()
}
/// `isFallFlying()`.
pub fn gliding(real: bool, on_ground: bool) -> bool {
    elytra_fly::gliding(real, on_ground)
}
/// `gliding` answered true because Bounce recast the elytra: the flag goes up with it.
pub fn recast() -> bool {
    elytra_fly::recast()
}
/// NoSlow's sneaking: only crawling is slow.
pub fn no_sneak_slow() -> bool {
    no_slow::sneaking()
}
/// Scaffold or Flight: `isShiftKeyDown()` says no.
pub fn no_shift() -> bool {
    scaffold::scaffolding() || flight::no_sneak()
}
/// The current's push on the player, as Velocity leaves it.
pub fn fluid_push(push: [f64; 3]) -> [f64; 3] {
    let [h, v] = velocity::liquids();
    [push[0] * h, push[1] * v, push[2] * h]
}
pub fn no_item_slow() -> bool {
    no_slow::items()
}
pub fn rage_sprint() -> bool {
    sprint::rage()
}
/// `Sprint.stopSprinting()`: whether an attack slows the player and ends the sprint.
pub fn stop_sprinting() -> bool {
    sprint::stop_sprinting()
}
/// Whether running may end by itself (Sprint keeps it up).
pub fn may_stop_sprint(in_water: bool) -> bool {
    !sprint::rage() || sprint::unsprint_in_water() && in_water
}
pub fn no_block_push() -> bool {
    velocity::blocks()
}
/// A block set this `stuckSpeedMultiplier`: whether it may.
pub fn may_be_stuck(m: [f64; 3]) -> bool {
    if m == [0.25, 0.05_f32.into(), 0.25] || m == [0.5, 0.25, 0.5] {
        !no_slow::cobweb()
    } else if m == [0.8_f32.into(), 0.75, 0.8_f32.into()] {
        !no_slow::berry_bush()
    } else {
        true
    }
}
pub fn friction(block: &str, friction: f32) -> f32 {
    if let Some(f) = slippy::friction(block) {
        return f;
    }
    if block == "minecraft:slime_block" && no_slow::slime_block() { 0.6 } else { friction }
}
pub fn speed(speed: f32, sprinting: bool) -> f32 {
    let walk = WALK.get();
    if !no_slow::slowness() || speed >= walk {
        speed
    } else if sprinting {
        (f64::from(walk) * 1.300_000_011_920_929) as f32
    } else {
        walk
    }
}
pub fn flying_speed() -> Option<f32> {
    flight::flying_speed()
}
pub fn cancel_bounce() -> bool {
    no_fall::cancel_bounce()
}
/// Sneak's packet mode or NoSlow's air-strict: the server hears that the player sneaks.
pub fn send_sneaking() -> bool {
    sneak::packet() || no_slow::air_strict()
}
/// NoSlow's slime: a step on it does not drag.
pub fn no_slime_drag() -> bool {
    no_slow::slime_block()
}
/// NoSlow's hunger: sprinting asks for no food.
pub fn no_hunger() -> bool {
    no_slow::hunger()
}
/// NoSlow's soul sand and honey: their speed factor is a plain block's.
pub fn any_block_like_stone() -> bool {
    no_slow::soul_sand() || no_slow::honey_block()
}
pub fn block_like_stone(block: &str) -> bool {
    match block {
        "minecraft:soul_sand" => no_slow::soul_sand(),
        "minecraft:honey_block" => no_slow::honey_block(),
        _ => false,
    }
}
/// Jesus: powder snow holds without leather boots.
pub fn on_powder_snow() -> bool {
    jesus::can_walk_on_powder_snow()
}
/// `onInsideBubbleColumn` / `onAboveBubbleColumn`.
pub fn in_bubble_column() {
    jesus::in_bubble_column();
}
/// What of a push by an entity stays, on x and z.
pub fn entity_push() -> f64 {
    velocity::entity_push()
}
/// Whether an entity pushes the player: not a fake player with `doNotPush`.
pub fn pushes(id: u32) -> bool {
    !crate::fakes::get(id).is_some_and(|f| f.do_not_push)
}
/// The crosshair stops at this entity (`noHit`).
pub fn hits(id: u32) -> bool {
    !crate::fakes::get(id).is_some_and(|f| f.no_hit)
}
/// Riptide's push, and whether it needs water or rain.
pub fn riptide_boost() -> f64 {
    trident_boost::multiplier()
}
pub fn riptide_out_of_water() -> bool {
    trident_boost::allow_out_of_water()
}

thread_local! {
    /// The vehicle this client moves right now, and whether the module took its move.
    static DRIVEN: RefCell<Option<(Driven, [f64; 3], bool)>> = const { RefCell::new(None) };
}
/// Before a driven vehicle's tick; `stuck` is what its velocity is multiplied by before its move is asked.
pub fn drive(entity: Driven, stuck: [f64; 3]) {
    DRIVEN.set(Some((entity, stuck, false)));
}
/// After it: whether its yaw is the player's now.
pub fn driven() -> bool {
    DRIVEN.take().is_some_and(|(.., moved)| moved) && entity_control::lock_yaw()
}
/// `EntityMoveEvent`, for the driven vehicle only.
pub fn entity_move(id: u32, delta: &mut [f64; 3]) {
    let Some((entity, stuck)) = DRIVEN.with_borrow(|d| d.as_ref().map(|(e, s, _)| (e.clone(), *s))) else { return };
    let Some(me) = me().filter(|_| entity.id == id) else { return };
    let velocity = std::array::from_fn(|i| delta[i] / stuck[i]);
    if let Some(new) = entity_control::entity_move(me, &entity, velocity) {
        *delta = std::array::from_fn(|i| new[i] * stuck[i]);
        DRIVEN.with_borrow_mut(|d| d.iter_mut().for_each(|(.., moved)| *moved = true));
    }
}
