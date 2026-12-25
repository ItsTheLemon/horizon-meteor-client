//! `utils.world.BlockUtils` breaking/interacting, `SwingMode` and `Rotations`. The game's own
//! `MultiPlayerGameMode` calls are reached through `native/remote.rs` (compiled inside the game's
//! `game::remote` module); the table is good from the HEAD of a client tick until that tick's hook ends.
use mod_api::{BlockState, ClientHost, ClipBlock, ClipFluid, HostBlockStates, StateCollision};
use std::cell::Cell;

pub struct Ops {
    pub start_destroy: fn(*mut (), [i32; 3], [i32; 3]) -> bool,
    pub continue_destroy: fn(*mut (), [i32; 3], [i32; 3]) -> bool,
    pub stop_destroy: fn(*mut ()),
    pub is_destroying: fn(*mut ()) -> bool,
    pub swing_client: fn(*mut ()),
    pub swing_packet: fn(*mut ()),
    pub use_item_on: fn(*mut (), [i32; 3], [i32; 3], [f64; 3], bool, bool) -> bool,
    pub destroy_progress: fn(*mut (), [i32; 3]) -> f32,
    pub reset_destroy_delay: fn(*mut ()),
    pub set_night_vision: fn(*mut (), bool),
    pub smooth_camera: fn(*mut ()) -> bool,
    pub set_smooth_camera: fn(*mut (), bool),
    /// A bare `ServerboundPlayerActionPacket` (0 start, 2 abort, 3 stop) with the next sequence.
    pub destroy_action: fn(*mut (), [i32; 3], [i32; 3], u8),
    /// A bare `ServerboundUseItemOnPacket` of the main hand with the next sequence; where on the block.
    pub use_packet: fn(*mut (), [i32; 3], [i32; 3], [f32; 3]),
    pub break_state: fn(*mut ()) -> BreakState,
    /// `Inventory.setSelectedSlot` and `syncSelected`.
    pub select_slot: fn(*mut (), u8),
    /// `ServerboundInteractPacket`: entity id, off hand, the hit point from the entity, sneaking.
    pub interact_entity: fn(*mut (), u32, bool, [f64; 3], bool),
    pub sheared: fn(*mut (), u32) -> bool,
    /// The open furnace's (lit, lit total, cooking, cooking total) or brewing stand's
    /// (brew time, fuel, total brew time, total fuel) `ContainerData`.
    pub menu_data: fn(*mut ()) -> Option<[i32; 4]>,
    /// `recipeAccess().propertySet(set).test(item)`, sets and items by id.
    pub in_recipe_set: fn(*mut (), &str, &str) -> bool,
    /// Whether the stack in hotbar slot is the block's tool, and its mining speed on it.
    pub tool: fn(*mut (), u8, [i32; 3]) -> (bool, f32),
    /// `getDestroyProgress` as if that hotbar slot were held.
    pub break_delta: fn(*mut (), u8, [i32; 3]) -> f32,
    /// The local player's position and delta movement.
    pub motion: fn(*mut ()) -> Option<([f64; 3], [f64; 3])>,
    /// `setPos` with a zero delta movement.
    pub set_position: fn(*mut (), [f64; 3]),
    /// `gameMode.useItem` with the main hand, and `releaseUsingItem`.
    pub use_item: fn(*mut ()),
    pub release_item: fn(*mut ()),
    pub using_item: fn(*mut ()) -> bool,
    /// End crystals (id, position): the client keeps them apart from other entities.
    pub crystals: fn(*mut ()) -> Vec<(u32, [f64; 3])>,
    pub items_in_water: fn(*mut ()) -> Vec<u32>,
    pub local_server: fn(*mut ()) -> bool,
    /// The level's (rain, thunder), then optionally set.
    pub weather: fn(*mut (), Option<(f32, f32)>) -> (f32, f32),
    pub mob_flags: fn(*mut (), u32) -> Option<MobFlags>,
    /// The default world clock's ticks, then optionally set to (ticks, rate).
    pub clock: fn(*mut (), Option<(i64, f32)>) -> Option<i64>,
}

/// `player.position()` and `getDeltaMovement()`.
pub fn motion() -> Option<([f64; 3], [f64; 3])> {
    call(|g, o| (o.motion)(g)).flatten()
}

pub fn set_position(pos: [f64; 3]) {
    call(|g, o| (o.set_position)(g, pos));
}

pub fn use_item() {
    call(|g, o| (o.use_item)(g));
}

pub fn release_item() {
    HOLD_USE.set(false);
    call(|g, o| (o.release_item)(g));
}

pub fn using_item() -> bool {
    call(|g, o| (o.using_item)(g)) == Some(true)
}

pub fn clock(set: Option<(i64, f32)>) -> Option<i64> {
    call(|g, o| (o.clock)(g, set)).flatten()
}

/// What a mob's client copy knows that the mod API does not give.
#[derive(Clone, Copy)]
pub struct MobFlags {
    /// `EnderMan.isCreepy`.
    pub creepy: bool,
    pub fire_immune: bool,
    pub in_powder_snow: bool,
    /// `Entity.noPhysics`: a trident coming back with loyalty.
    pub no_physics: bool,
}

pub fn mob_flags(e: mod_api::EntityRef) -> Option<MobFlags> {
    call(|g, o| (o.mob_flags)(g, e.id())).flatten()
}

/// The rain and thunder levels before an optional set; `None` outside a tick.
pub fn weather(set: Option<(f32, f32)>) -> Option<(f32, f32)> {
    call(|g, o| (o.weather)(g, set))
}

/// `mc.isLocalServer()`.
pub fn local_server() -> bool {
    call(|g, o| (o.local_server)(g)).unwrap_or(false)
}

pub fn items_in_water() -> Vec<u32> {
    call(|g, o| (o.items_in_water)(g)).unwrap_or_default()
}

pub fn crystals() -> Vec<(u32, [f64; 3])> {
    call(|g, o| (o.crystals)(g)).unwrap_or_default()
}

/// Keeps the game from releasing an item a module is drawing with the use key up.
pub fn hold_use(on: bool) {
    HOLD_USE.set(on);
}

pub fn holds_use() -> bool {
    HOLD_USE.get()
}

thread_local! {
    static HOLD_USE: Cell<bool> = const { Cell::new(false) };
    static CONTENTS: Cell<i32> = const { Cell::new(-1) };
    static TIME_PACKET: Cell<Option<std::time::Instant>> = const { Cell::new(None) };
}

/// The id of the last menu whose contents arrived.
pub fn contents_received(id: Option<i32>) -> i32 {
    if let Some(id) = id {
        CONTENTS.set(id);
    }
    CONTENTS.get()
}

pub fn time_packet() {
    TIME_PACKET.set(Some(std::time::Instant::now()));
}

/// `TickRate.getTimeSinceLastTick`, in seconds.
pub fn since_last_tick() -> f32 {
    TIME_PACKET.get().map_or(0.0, |t| t.elapsed().as_secs_f32())
}

/// What is being broken: our own block with `destroyProgress`, and the level's cracks (stage 0-9).
#[derive(Default)]
pub struct BreakState {
    pub own: Option<([i32; 3], f32)>,
    pub cracks: Vec<([i32; 3], u8)>,
}

thread_local! {
    static ARMED: Cell<Option<(*mut (), &'static Ops)>> = const { Cell::new(None) };
    static BREAKING: Cell<bool> = const { Cell::new(false) };
    static BREAKING_THIS_TICK: Cell<bool> = const { Cell::new(false) };
    static SERVER: Cell<(f32, f32)> = const { Cell::new((0.0, 0.0)) };
    static ROTATED: Cell<bool> = const { Cell::new(false) };
    static ROTATING: Cell<bool> = const { Cell::new(false) };
}

pub fn arm(game: *mut (), ops: &'static Ops) {
    ARMED.set(Some((game, ops)));
}

/// For one game event inside or outside a tick: put back what it returns.
pub fn swap_armed(armed: Option<(*mut (), &'static Ops)>) -> Option<(*mut (), &'static Ops)> {
    ARMED.replace(armed)
}

pub fn disarm() {
    ARMED.set(None);
    crate::player_ops::arm(None);
}

fn call<R>(f: impl FnOnce(*mut (), &'static Ops) -> R) -> Option<R> {
    ARMED.get().map(|(game, ops)| f(game, ops))
}

/// `BlockUtils.breaking`: the attack key leaves this mining alone.
pub fn breaking() -> bool {
    BREAKING.get()
}

/// `TickEvent.Pre` at `HIGHEST`.
pub fn tick_start() {
    BREAKING_THIS_TICK.set(false);
    ROTATING.set(false);
}

/// `TickEvent.Post` at `LOWEST`.
pub fn tick_end(host: &mut dyn ClientHost) {
    if !BREAKING_THIS_TICK.get() && BREAKING.replace(false) {
        call(|g, o| (o.stop_destroy)(g));
    }
    // the server gets the real look back once nothing turns it any more
    if !ROTATING.get() && ROTATED.replace(false) {
        if let Some([yaw, pitch]) = host.local_rotation() {
            send_rotation(host, yaw, pitch);
        }
    }
}

fn send_rotation(host: &mut dyn ClientHost, yaw: f32, pitch: f32) {
    crate::game::send_move(host, None, Some([yaw, pitch]), None);
}

/// `Rotations.serverYaw`/`serverPitch` while `Rotations.rotating`.
pub fn server_rotation() -> Option<(f32, f32)> {
    if crate::rotations::rotating() {
        let [yaw, pitch] = crate::rotations::server();
        return Some((yaw, pitch));
    }
    ROTATING.get().then(|| SERVER.get())
}

/// `Rotations.rotate`: the server sees the player look this way.
pub fn rotate(host: &mut dyn ClientHost, yaw: f64, pitch: f64) {
    ROTATING.set(true);
    ROTATED.set(true);
    SERVER.set((yaw as f32, pitch as f32));
    send_rotation(host, yaw as f32, pitch as f32);
}

pub fn eye(host: &dyn ClientHost) -> Option<([f64; 3], f64)> {
    let e = crate::utils::me(host)?;
    Some((e.position(host)?, f64::from(e.eye_height(host)?)))
}

pub fn wrap_degrees(d: f32) -> f32 {
    let mut d = d % 360.0;
    if d >= 180.0 {
        d -= 360.0;
    }
    if d < -180.0 {
        d += 360.0;
    }
    d
}

/// `Rotations.getYaw(pos)` / `getPitch(pos)` of a block's centre.
pub fn angles_to(host: &dyn ClientHost, pos: [i32; 3]) -> Option<(f64, f64)> {
    let (p, eye_height) = eye(host)?;
    let [yaw, pitch] = host.local_rotation()?;
    let d = [f64::from(pos[0]) + 0.5 - p[0], f64::from(pos[1]) + 0.5 - (p[1] + eye_height), f64::from(pos[2]) + 0.5 - p[2]];
    let y = d[2].atan2(d[0]).to_degrees() as f32 - 90.0;
    let flat = (d[0] * d[0] + d[2] * d[2]).sqrt();
    let x = -(d[1].atan2(flat).to_degrees()) as f32;
    Some((f64::from(yaw + wrap_degrees(y - yaw)), f64::from(pitch + wrap_degrees(x - pitch))))
}

/// `SwingMode.of(client).attackSwing`: a client swing, or only the packet.
pub fn attack_swing(client: bool) {
    call(|g, o| if client { (o.swing_client)(g) } else { (o.swing_packet)(g) });
}

pub fn is_creative(host: &dyn ClientHost) -> bool {
    host.local_player().and_then(|p| p.is_creative(host)).unwrap_or(false)
}

/// `state.getShape(..) != Shapes.empty()`. The outline by state alone: the client has no
/// positional outline query.
pub fn has_outline(host: &dyn ClientHost, state: BlockState) -> bool {
    host.state_outline(state).is_some_and(|s| !s.is_empty())
}

/// The collision boxes by state alone (empty when they depend on the position).
pub fn collision_boxes(host: &dyn ClientHost, state: BlockState) -> Vec<[f64; 6]> {
    match host.block_states().collision(state) {
        Some(StateCollision::Fixed(b) | StateCollision::Contextual(b)) => b,
        _ => Vec::new(),
    }
}

/// `BlockUtils.canBreak`.
pub fn can_break(host: &dyn ClientHost, pos: [i32; 3]) -> bool {
    let Some(level) = host.client_session().client_level() else { return false };
    let Some(state) = level.block_state(host, pos) else { return false };
    if !is_creative(host) && host.block_states().destroy_speed(state).is_some_and(|s| s < 0.0) {
        return false;
    }
    has_outline(host, state)
}

/// `BlockUtils.canInstaBreak`.
pub fn can_insta_break(host: &dyn ClientHost, pos: [i32; 3]) -> bool {
    is_creative(host) || call(|g, o| (o.destroy_progress)(g, pos)).unwrap_or(0.0) >= 1.0
}

/// `BlockUtils.getDirection`, as the face's unit vector.
pub fn direction(host: &dyn ClientHost, pos: [i32; 3]) -> [i32; 3] {
    let fallback = [0, 1, 0];
    let (Some(level), Some((p, eye_height))) = (host.client_session().client_level(), eye(host)) else { return fallback };
    let eye_y = p[1] + eye_height;
    let boxes = level.block_state(host, pos).map(|s| collision_boxes(host, s)).unwrap_or_default();
    let max = boxes.iter().map(|b| b[4]).fold(f64::NEG_INFINITY, f64::max);
    let min = boxes.iter().map(|b| b[1]).fold(f64::INFINITY, f64::min);
    let replaceable = |y: i32| {
        level
            .block_state(host, [pos[0], y, pos[2]])
            .and_then(|s| host.block_states().replaceable(s))
            .unwrap_or(false)
    };
    if eye_y > f64::from(pos[1]) + max && replaceable(pos[1] + 1) {
        return [0, 1, 0];
    }
    if eye_y < f64::from(pos[1]) + min && replaceable(pos[1] - 1) {
        return [0, -1, 0];
    }
    let dx = pos[0] - p[0].floor() as i32;
    let dz = pos[2] - p[2].floor() as i32;
    if dx.abs() > dz.abs() {
        [if dx > 0 { -1 } else { 1 }, 0, 0]
    } else {
        [0, 0, if dz > 0 { -1 } else { 1 }]
    }
}

/// `BlockUtils.breakBlock`. The destroy cooldown is the caller's to zero (`reset_destroy_delay`).
pub fn break_block(host: &dyn ClientHost, pos: [i32; 3], swing: bool) -> bool {
    if !can_break(host, pos) {
        return false;
    }
    if crate::modules::player::instant_rebreak::breaks(host, pos) {
        return true;
    }
    let face = direction(host, pos);
    let called = call(|g, o| {
        if (o.is_destroying)(g) {
            (o.continue_destroy)(g, pos, face);
        } else {
            (o.start_destroy)(g, pos, face);
        }
    });
    if called.is_none() {
        return false;
    }
    attack_swing(swing);
    BREAKING.set(true);
    BREAKING_THIS_TICK.set(true);
    true
}

/// Nuker's and PacketMine's `packet-mine`: start and stop at once.
pub fn packet_mine(host: &dyn ClientHost, pos: [i32; 3], swing: bool) {
    let face = direction(host, pos);
    call(|g, o| (o.destroy_action)(g, pos, face, 0));
    attack_swing(swing);
    call(|g, o| (o.destroy_action)(g, pos, face, 3));
}

/// Fullbright's Potion mode: a client-only night vision effect of 420 ticks, or its removal.
pub fn set_night_vision(on: bool) {
    call(|g, o| (o.set_night_vision)(g, on));
}

pub fn smooth_camera() -> bool {
    call(|g, o| (o.smooth_camera)(g)).unwrap_or(false)
}

/// `options.smoothCamera`.
pub fn set_smooth_camera(on: bool) {
    call(|g, o| (o.set_smooth_camera)(g, on));
}

/// `BlockBreakingCooldownEvent` with a cooldown of 0.
pub fn reset_destroy_delay() {
    call(|g, o| (o.reset_destroy_delay)(g));
}

/// `BlockUtils.interact` with the main hand on the centre of `pos`, from inside.
pub fn interact_block(host: &dyn ClientHost, pos: [i32; 3], swing: bool) {
    let face = direction(host, pos);
    let point = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
    if call(|g, o| (o.use_item_on)(g, pos, face, point, true, false)) == Some(true) {
        attack_swing(swing);
    }
}

/// Whether the block is hidden behind another from the eyes.
pub fn behind_blocks(host: &dyn ClientHost, pos: [i32; 3]) -> bool {
    let (Some(level), Some((p, eye_height))) = (host.client_session().client_level(), eye(host)) else { return false };
    let center = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
    level
        .clip(host, [p[0], p[1] + eye_height, p[2]], center, ClipBlock::Collider, ClipFluid::None)
        .is_some_and(|h| !h.miss && h.block != pos)
}

/// Inside a tick only.
pub fn break_state() -> BreakState {
    call(|g, o| (o.break_state)(g)).unwrap_or_default()
}

pub fn select_slot(slot: u8) {
    call(|g, o| (o.select_slot)(g, slot));
}

/// `gameMode.interact(player, entity, hit at the box's centre, hand)`.
pub fn interact_entity(host: &dyn ClientHost, entity: mod_api::EntityRef, offhand: bool) {
    let (Some(at), Some([min, max])) = (entity.position(host), entity.bounding_box(host)) else { return };
    let location = std::array::from_fn(|i| (min[i] + max[i]) / 2.0 - at[i]);
    let sneaking = crate::utils::player_entity(host).and_then(|p| p.is_crouching(host)).unwrap_or(false);
    call(|g, o| (o.interact_entity)(g, entity.id(), offhand, location, sneaking));
}

pub fn sheared(entity: mod_api::EntityRef) -> bool {
    call(|g, o| (o.sheared)(g, entity.id())).unwrap_or(false)
}

/// `Rotations.getYaw(vec)` / `getPitch(vec)`.
pub fn angles_to_point(host: &dyn ClientHost, at: [f64; 3]) -> Option<(f64, f64)> {
    let (p, eye_height) = eye(host)?;
    let [yaw, pitch] = host.local_rotation()?;
    let d = [at[0] - p[0], at[1] - (p[1] + eye_height), at[2] - p[2]];
    let y = d[2].atan2(d[0]).to_degrees() as f32 - 90.0;
    let flat = (d[0] * d[0] + d[2] * d[2]).sqrt();
    let x = -(d[1].atan2(flat).to_degrees()) as f32;
    Some((f64::from(yaw + wrap_degrees(y - yaw)), f64::from(pitch + wrap_degrees(x - pitch))))
}

/// `Rotations.getYaw(entity)` / `getPitch(entity)`: at the middle of its height.
pub fn angles_to_entity(host: &dyn ClientHost, entity: mod_api::EntityRef) -> Option<(f64, f64)> {
    let (p, eye_height) = eye(host)?;
    let [yaw, pitch] = host.local_rotation()?;
    let at = entity.position(host)?;
    let [min, max] = entity.bounding_box(host)?;
    let d = [at[0] - p[0], at[1] + (max[1] - min[1]) / 2.0 - (p[1] + eye_height), at[2] - p[2]];
    let y = d[2].atan2(d[0]).to_degrees() as f32 - 90.0;
    let flat = (d[0] * d[0] + d[2] * d[2]).sqrt();
    let x = -(d[1].atan2(flat).to_degrees()) as f32;
    Some((f64::from(yaw + wrap_degrees(y - yaw)), f64::from(pitch + wrap_degrees(x - pitch))))
}

pub fn rotate_to_entity(host: &mut dyn ClientHost, entity: mod_api::EntityRef) {
    if let Some((yaw, pitch)) = angles_to_entity(host, entity) {
        rotate(host, yaw, pitch);
    }
}

pub fn menu_data() -> Option<[i32; 4]> {
    call(|g, o| (o.menu_data)(g)).flatten()
}

pub fn in_recipe_set(set: &str, item: &str) -> bool {
    call(|g, o| (o.in_recipe_set)(g, set, item)).unwrap_or(false)
}

/// `BlockUtils.interact(hit, hand, swing)` with a hit of the caller's.
pub fn use_item_on(pos: [i32; 3], face: [i32; 3], point: [f64; 3], offhand: bool) -> bool {
    crate::modules::BLOCK_REFUSED.set(false);
    call(|g, o| (o.use_item_on)(g, pos, face, point, false, offhand)) == Some(true) && !crate::modules::BLOCK_REFUSED.get()
}

/// The same with a `BlockHitResult` that says it is inside the block, which the packet carries.
pub fn use_item_on_inside(pos: [i32; 3], face: [i32; 3], point: [f64; 3], offhand: bool) -> bool {
    crate::modules::BLOCK_REFUSED.set(false);
    call(|g, o| (o.use_item_on)(g, pos, face, point, true, offhand)) == Some(true) && !crate::modules::BLOCK_REFUSED.get()
}

pub fn tool(slot: u8, pos: [i32; 3]) -> (bool, f32) {
    call(|g, o| (o.tool)(g, slot, pos)).unwrap_or((false, 1.0))
}

pub fn break_delta(slot: u8, pos: [i32; 3]) -> f32 {
    call(|g, o| (o.break_delta)(g, slot, pos)).unwrap_or(0.0)
}

/// `ServerboundPlayerActionPacket` alone: 0 start, 1 change face, 2 abort, 3 stop.
pub fn use_packet(pos: [i32; 3], face: [i32; 3], cursor: [f32; 3]) {
    call(|g, o| (o.use_packet)(g, pos, face, cursor));
}
/// `action`: 0 starts, 1 changes the face, 2 aborts, 3 stops (26.3's `ServerboundPlayerActionPacket.Action`).
pub fn destroy_action(pos: [i32; 3], face: [i32; 3], action: u8) {
    call(|g, o| (o.destroy_action)(g, pos, face, action));
}

/// `InvUtils.findFastestTool`: the hotbar's quickest correct tool.
pub fn fastest_tool(pos: [i32; 3]) -> Option<u8> {
    let mut best = (1.0, None);
    for slot in 0..9 {
        let (correct, speed) = tool(slot, pos);
        if correct && speed > best.0 {
            best = (speed, Some(slot));
        }
    }
    best.1
}

/// `blockInteractionRange()`.
pub fn block_reach(host: &dyn ClientHost) -> f64 {
    crate::utils::player_entity(host)
        .and_then(|me| host.living(me))
        .and_then(|l| l.attribute_value(host, "minecraft:block_interaction_range"))
        .unwrap_or(4.5)
}

/// Distance from the eyes (`PlayerUtils.isWithinReach`).
pub fn within_reach(host: &dyn ClientHost, at: [f64; 3]) -> bool {
    let Some((p, eye_height)) = eye(host) else { return false };
    let d = [at[0] - p[0], at[1] - (p[1] + eye_height), at[2] - p[2]];
    let reach = block_reach(host);
    d.iter().map(|c| c * c).sum::<f64>() <= reach * reach
}

/// `state.getDestroyProgress(player, level, pos)`.
pub fn destroy_progress(pos: [i32; 3]) -> f32 {
    call(|g, o| (o.destroy_progress)(g, pos)).unwrap_or(0.0)
}
