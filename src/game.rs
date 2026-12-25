//! More of the game's own client state and calls, through `native/game.rs` (compiled inside the game's
//! `game::remote` module, like `interact`). Good inside a tick, the movement packets and rotation
//! callbacks; unlike `ClientHost::send_packet`, which waits for the hook to end, a packet sent here
//! leaves at once, in order with the game's own.
use mod_api::ClientHost;
use std::cell::Cell;

pub struct Ops {
    pub look: fn(*mut ()) -> [f32; 2],
    pub set_look: fn(*mut (), [f32; 2]),
    /// `ServerboundMovePlayerPacket`: position, look, on ground, horizontal collision.
    pub send_move: fn(*mut (), Option<[f64; 3]>, Option<[f32; 2]>, bool, bool),
    pub set_position: fn(*mut (), [f64; 3]),
    pub is_destroying: fn(*mut ()) -> bool,
    pub beds_explode: fn(*mut ()) -> bool,
    pub is_solid: fn(*mut (), [i32; 3]) -> bool,
    pub attribute_index: fn(*mut (), &str) -> Option<i32>,
    pub attack: fn(*mut (), u32),
    pub send_attack: fn(*mut (), u32),
    /// `ServerboundUseItemOnPacket` alone: block, face, point, offhand.
    /// Block, face, point, off hand, and whether the hit is inside the block.
    pub send_use_on: fn(*mut (), [i32; 3], [i32; 3], [f64; 3], bool, bool),
    /// `ServerboundUseItemPacket` with the next sequence: off hand, and the look it says.
    pub send_use: fn(*mut (), bool, [f32; 2]),
    pub send_punch: fn(*mut ()),
    pub send_tick_end: fn(*mut ()),
    /// A `ServerboundContainerClickPacket` of the open menu by itself: slot, button,
    /// `ContainerInput`, and the slot whose stack it says is carried after it.
    pub send_click: fn(*mut (), i16, i8, i32, i16),
    pub select_trade: fn(*mut (), i32),
    pub send_carried: fn(*mut (), u8),
    pub sync_carried: fn(*mut ()),
    /// Hand (off), and whether it is an attack's animation.
    pub swing: fn(*mut (), bool, bool),
    pub use_item: fn(*mut (), bool) -> bool,
    pub release_item: fn(*mut ()),
    pub jump: fn(*mut ()),
    pub attack_key: fn(*mut ()) -> bool,
    pub mob: fn(*mut (), u32) -> Option<crate::mobs::Mob>,
    /// The pose of the player's own model, drawn or not.
    pub own_pose: fn(*mut ()) -> Option<crate::mobs::Pose>,
    /// `mc.options.keyUse.isDown()`.
    pub use_key: fn(*mut ()) -> bool,
    pub use_ticks: fn(*mut ()) -> i32,
    /// `fallDistance`, `horizontalCollision`.
    pub fall: fn(*mut ()) -> (f64, bool),
    /// The first effect of a potion.
    pub potion_effects: fn(&str) -> Vec<&'static str>,
    pub reset_attack_strength: fn(*mut ()),
    pub set_velocity: fn(*mut (), [f64; 3]),
    pub clear_block: fn(*mut (), [i32; 3]),
    pub set_block: fn(*mut (), [i32; 3], mod_api::BlockState),
    /// `ABORT_DESTROY_BLOCK` upwards, without a sequence number.
    pub abort_destroy: fn(*mut (), [i32; 3]),
    pub cracked: fn(*mut (), [i32; 3]) -> bool,
}

thread_local! {
    static ARMED: Cell<Option<(*mut (), &'static Ops)>> = const { Cell::new(None) };
    static EVENT: Cell<bool> = const { Cell::new(false) };
}

pub fn arm(game: *mut (), ops: &'static Ops) {
    ARMED.set(Some((game, ops)));
}

/// [`arm`] for one event inside another: gives back what was armed.
pub fn swap_armed(armed: Option<(*mut (), &'static Ops)>) -> Option<(*mut (), &'static Ops)> {
    ARMED.replace(armed)
}

pub(crate) fn disarm() {
    ARMED.set(None);
}

/// Before an event between ticks (a key, a click, a chat line, a join) in which modules run:
/// whether the tables are to be armed for it, which they are not inside a tick that armed them.
pub fn event_begins() -> bool {
    let free = ARMED.get().is_none();
    EVENT.set(free);
    free
}

/// The end of such an event's hook.
pub fn event_ends() {
    if EVENT.replace(false) {
        finished();
        crate::client::disarm();
    }
}

fn call<R>(f: impl FnOnce(*mut (), &'static Ops) -> R) -> Option<R> {
    ARMED.get().map(|(game, ops)| f(game, ops))
}

/// `player.getYRot()`, `getXRot()` as the client holds them now.
pub fn look() -> [f32; 2] {
    call(|g, o| (o.look)(g)).unwrap_or_default()
}

/// `setYRot` and `setXRot`, without a turn's interpolation or clamping.
pub fn set_look(look: [f32; 2]) {
    call(|g, o| (o.set_look)(g, look));
}

/// `new ServerboundMovePlayerPacket.Pos / Rot / PosRot / StatusOnly(.., onGround, horizontalCollision)`;
/// `on_ground` None is the player's own.
pub fn send_move(host: &dyn ClientHost, pos: Option<[f64; 3]>, look: Option<[f32; 2]>, on_ground: Option<bool>) {
    let on_ground = on_ground.unwrap_or_else(|| host.local_is_on_ground());
    let collision = call(|g, o| (o.fall)(g)).is_some_and(|f| f.1);
    if let Some([yaw, _]) = look {
        SENT_YAW.set(yaw);
    }
    call(|g, o| (o.send_move)(g, pos, look, on_ground, collision));
}

/// `SendMovementPacketsEvent.Pre` and `Post`, from the mixins.
pub fn movement_pre(host: &mut dyn ClientHost, own_camera: bool) {
    crate::rotations::movement_pre(own_camera);
    crate::modules::each_active(|m, b| b.movement_packets_pre(m, &mut *host));
}

pub fn movement_post(host: &mut dyn ClientHost, own_camera: bool) {
    SENT_YAW.set(look()[0]);
    crate::rotations::movement_post(host, own_camera);
    crate::modules::each_active(|m, b| b.movement_packets_post(m, &mut *host));
    crate::interact::disarm();
    disarm();
}

/// `mc.player.setPos`.
pub fn set_position(at: [f64; 3]) {
    call(|g, o| (o.set_position)(g, at));
}

/// `new ServerboundPlayerActionPacket(ABORT_DESTROY_BLOCK, pos, Direction.UP)`, outside a prediction.
pub fn abort_destroy(pos: [i32; 3]) {
    call(|g, o| (o.abort_destroy)(g, pos));
}

/// `startPrediction(level, sequence -> new ServerboundUseItemOnPacket(hand, hit, sequence))`: the packet alone.
pub fn send_use_on(pos: [i32; 3], face: [i32; 3], point: [f64; 3], offhand: bool) {
    call(|g, o| (o.send_use_on)(g, pos, face, point, offhand, false));
}

/// [`send_use_on`] with a hit that says it is inside the block.
pub fn send_use_on_inside(pos: [i32; 3], face: [i32; 3], point: [f64; 3], offhand: bool) {
    call(|g, o| (o.send_use_on)(g, pos, face, point, offhand, true));
}

/// `ServerboundUseItemPacket` alone.
pub fn send_use(offhand: bool, look: [f32; 2]) {
    call(|g, o| (o.send_use)(g, offhand, look));
}

thread_local! {
    /// The yaw of the last movement packet that had one.
    static SENT_YAW: Cell<f32> = const { Cell::new(0.0) };
}

pub fn sent_yaw() -> f32 {
    SENT_YAW.get()
}

pub fn set_sent_yaw(yaw: f32) {
    SENT_YAW.set(yaw);
}

pub fn use_key() -> bool {
    call(|g, o| (o.use_key)(g)).unwrap_or(false)
}

/// `mc.options.keyUse.setDown(down)`.
pub fn set_use_key(host: &mut dyn ClientHost, down: bool) {
    let _ = host.set_mapping_down("key.use", down);
}

/// `mc.player.fallDistance`: the entity's own is a server's.
pub fn fall_distance() -> f64 {
    call(|g, o| (o.fall)(g)).map(|f| f.0).or_else(|| Some(crate::motion::body()?.fall_distance)).unwrap_or(0.0)
}

/// `mc.player.getTicksUsingItem()`.
pub fn use_ticks() -> i32 {
    call(|g, o| (o.use_ticks)(g)).unwrap_or(0)
}

/// `BowItem.getPowerForTime(mc.player.getTicksUsingItem())`.
pub fn bow_power() -> f32 {
    let pow = use_ticks() as f32 / 20.0;
    ((pow * pow + pow * 2.0) / 3.0).min(1.0)
}

/// The effects of a potion, as their ids.
pub fn potion_effects(potion: &str) -> Vec<String> {
    call(|_, o| (o.potion_effects)(potion)).unwrap_or_default().into_iter().map(|e| format!("minecraft:{e}")).collect()
}

/// `mc.player.resetOnlyAttackStrengthTicker()`.
pub fn reset_attack_strength() {
    call(|g, o| (o.reset_attack_strength)(g));
}

/// `mc.player.setDeltaMovement`.
pub fn set_velocity(v: [f64; 3]) {
    call(|g, o| (o.set_velocity)(g, v));
}

/// `mc.level.setBlock(pos, Blocks.AIR.defaultBlockState(), 0)`, on this client alone.
pub fn clear_block(pos: [i32; 3]) {
    call(|g, o| (o.clear_block)(g, pos));
}

/// `mc.level.setBlockAndUpdate(pos, state)`, on this client alone.
pub fn set_block(pos: [i32; 3], state: mod_api::BlockState) {
    call(|g, o| (o.set_block)(g, pos, state));
}

/// `mc.gameMode.isDestroying()`.
pub fn is_destroying() -> bool {
    call(|g, o| (o.is_destroying)(g)).unwrap_or(false)
}

/// `BedRule.explodes` of this dimension.
pub fn beds_explode() -> bool {
    call(|g, o| (o.beds_explode)(g)).unwrap_or(false)
}

/// `state.isSolid()` of the block here.
pub fn is_solid(pos: [i32; 3]) -> bool {
    call(|g, o| (o.is_solid)(g, pos)).unwrap_or(false)
}

/// An attribute's index in the registry, as the packets name it.
pub fn attribute_index(id: &str) -> Option<i32> {
    call(|g, o| (o.attribute_index)(g, id)).flatten()
}

/// `mc.gameMode.attack(mc.player, entity)`, with its `AttackEntityEvent`.
pub fn attack(entity: mod_api::EntityRef) {
    call(|g, o| (o.attack)(g, entity.id()));
}

/// `new ServerboundAttackPacket(id)` alone.
pub fn send_attack(id: u32) {
    call(|g, o| (o.send_attack)(g, id));
}

/// `ServerboundPunchPacket.INSTANCE` alone.
pub fn send_punch() {
    call(|g, o| (o.send_punch)(g));
}

/// `ServerboundSelectTradePacket`.
pub fn select_trade(index: i32) {
    call(|g, o| (o.select_trade)(g, index));
}

/// A click packet with no change of the menu on this side; it says that `from`'s stack is carried after it.
pub fn send_click(slot: i16, button: i8, input: i32, from: i16) {
    call(|g, o| (o.send_click)(g, slot, button, input, from));
}

/// `ServerboundClientTickEndPacket.INSTANCE` alone.
pub fn send_tick_end() {
    call(|g, o| (o.send_tick_end)(g));
}

/// `new ServerboundSetCarriedItemPacket(slot)` alone.
pub fn send_carried(slot: u8) {
    call(|g, o| (o.send_carried)(g, slot));
}

/// `ensureHasSentCarriedItem()`.
pub fn sync_carried() {
    call(|g, o| (o.sync_carried)(g));
}

crate::meteor_enum! {
    /// `utils.player.SwingMode`.
    pub enum SwingMode { Both => "Both", Packet => "Packet", Client => "Client", None => "None" }
}

impl SwingMode {
    pub fn of(client: bool) -> Self {
        if client { Self::Client } else { Self::Packet }
    }
    pub fn client(self) -> bool {
        matches!(self, Self::Client | Self::Both)
    }
}

/// `SwingMode.attackSwing(hand)`.
pub fn attack_swing(offhand: bool, mode: SwingMode) {
    call(|g, o| {
        if mode.client() {
            (o.swing)(g, offhand, true);
        }
        if matches!(mode, SwingMode::Packet | SwingMode::Both) {
            (o.send_punch)(g);
        }
    });
}

/// `SwingMode.interactSwing(hand)`: the server swings by itself.
pub fn interact_swing(offhand: bool, mode: SwingMode) {
    if mode.client() {
        call(|g, o| (o.swing)(g, offhand, false));
    }
}

/// `mc.gameMode.useItem(mc.player, hand)`: whether the use was consumed.
pub fn use_item(offhand: bool) -> bool {
    call(|g, o| (o.use_item)(g, offhand)).unwrap_or(false)
}

/// `mc.gameMode.releaseUsingItem(mc.player)`.
pub fn release_item() {
    call(|g, o| (o.release_item)(g));
}

/// `mc.player.jumpFromGround()`.
pub fn jump() {
    call(|g, o| (o.jump)(g));
}

/// `level.destructionProgress()`: whether anyone, this player too, is mining the block.
pub fn is_being_mined(pos: [i32; 3]) -> bool {
    call(|g, o| (o.cracked)(g, pos)).unwrap_or(false)
}

/// `connection.send(new ServerboundAttackPacket(id))`: the packet alone, heard by the modules like any other.
pub fn send_attack_packet(host: &mut dyn ClientHost, id: u32) {
    let mut cancel = false;
    crate::modules::each_active(|m, b| cancel |= b.attack_packet(m, &mut *host, id));
    if !cancel {
        send_attack(id);
    }
}

/// `mc.options.keyAttack.isDown()`.
pub fn attack_key() -> bool {
    call(|g, o| (o.attack_key)(g)).unwrap_or(false)
}

pub(crate) fn own_pose() -> Option<crate::mobs::Pose> {
    call(|g, o| (o.own_pose)(g)).flatten()
}

pub(crate) fn mob(id: u32) -> Option<crate::mobs::Mob> {
    call(|g, o| (o.mob)(g, id)).flatten()
}

thread_local! {
    static CANCEL_ATTACK: Cell<bool> = const { Cell::new(false) };
    static ADDED: std::cell::RefCell<Vec<u32>> = std::cell::RefCell::default();
}

/// `MultiPlayerGameMode.attack` and its packet, from the mixin at its head. True stops it all.
pub fn attacking(host: &mut dyn ClientHost, id: u32) -> bool {
    CANCEL_ATTACK.set(false);
    let mut cancel = false;
    crate::modules::each_active(|m, b| cancel = cancel || b.attack_entity_high(m, &mut *host, id));
    crate::modules::each_active(|m, b| cancel = cancel || b.attack_entity(m, &mut *host, id));
    if cancel {
        return true;
    }
    sync_carried();
    let mut no_packet = false;
    crate::modules::each_active(|m, b| no_packet |= b.attack_packet(m, &mut *host, id));
    CANCEL_ATTACK.set(no_packet);
    false
}

/// The attack's packet is on its way out: whether a module took it.
pub(crate) fn take_cancelled_attack() -> bool {
    CANCEL_ATTACK.replace(false)
}

/// What a packet from the server says, as far as the modules ask.
pub enum Received<'a> {
    EntityEvent { id: u32, event: i8 },
    Added(u32),
    Removed(&'a [u32]),
    Attribute { id: u32, attribute: i32, value: f64 },
    LivingFlags { id: u32, flags: i8 },
    Damaged(u32),
    Time,
    /// `ClientboundPlayerCombatKillPacket`
    CombatKill(u32),
}

/// `PacketEvent.Receive`, before the game applies the packet.
pub fn received(host: &mut dyn ClientHost, packet: Received<'_>) {
    match packet {
        Received::EntityEvent { id, event } => {
            for f in crate::listeners::all().iter().filter_map(|l| l.entity_event) {
                f(&mut *host, id, event);
            }
            crate::modules::each_active(|m, b| b.entity_event(m, &mut *host, id, event));
        }
        Received::Added(id) => ADDED.with_borrow_mut(|a| a.push(id)),
        Received::Removed(ids) => {
            for &id in ids {
                crate::modules::each_active(|m, b| b.entity_removed(m, &mut *host, id));
                crate::mobs::forget(id);
            }
        }
        Received::Attribute { id, attribute, value } => crate::mobs::set_attribute(id, attribute, value),
        Received::LivingFlags { id, flags } => crate::mobs::living_flags(id, flags),
        Received::Damaged(id) => crate::mobs::note_damage(id),
        Received::Time => crate::tick_rate::time_packet(),
        Received::CombatKill(id) => {
            if host.local_player().is_some_and(|p| p.entity().id() == id) {
                crate::modules::each_active(|m, b| b.player_killed(m, &mut *host));
            }
        }
    }
}

/// Whether an entity waits for its `EntityAddedEvent`.
pub fn has_added() -> bool {
    ADDED.with_borrow(|a| !a.is_empty())
}

/// `EntityAddedEvent`, once the game holds the entity.
pub fn added(host: &mut dyn ClientHost) {
    for id in ADDED.take() {
        crate::modules::each_active(|m, b| b.entity_added(m, &mut *host, id));
    }
}

/// The end of a hook outside the tick: the tables go stale.
pub fn finished() {
    crate::interact::disarm();
    disarm();
}
