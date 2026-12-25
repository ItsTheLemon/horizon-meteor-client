//! What the client knows about other entities. The mod API only reads the local player as a
//! living entity, so health, absorption, age and gear of everything else are copied from the
//! game's own mob list by the `mob_tags` mixin while it draws name tags each frame.
use mod_api::{ClientHost, Compound, EntityRef, EquipmentSlot, ItemStack, Tag};
use std::cell::RefCell;
use std::collections::HashMap;

/// A stack as the game holds it.
#[derive(Clone)]
pub struct Gear {
    pub id: String,
    pub count: u32,
    pub damage: u32,
    pub enchantments: Vec<(String, u32)>,
    pub custom_name: Option<String>,
}

impl Gear {
    pub fn stack(&self, host: &dyn ClientHost) -> Option<ItemStack> {
        let key = host.item_key(&mod_api::Identifier::parse(&self.id).ok()?)?;
        let mut stack = ItemStack::new(key, self.count.max(1))?;
        let mut patch = Compound::new();
        if !self.enchantments.is_empty() {
            let levels: Compound =
                self.enchantments.iter().map(|(id, level)| (id.as_str().into(), Tag::Int(*level as i32))).collect();
            patch.insert("minecraft:enchantments".into(), Tag::Compound(levels));
        }
        if self.damage > 0 {
            patch.insert("minecraft:damage".into(), Tag::Int(self.damage as i32));
        }
        if !patch.is_empty() {
            // a refused patch leaves the plain item
            let _ = stack.set_components(patch);
        }
        Some(stack)
    }
}

/// What `LivingEntityRenderer.extractRenderState` reads: pairs are the last tick's value and this one's.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pose {
    pub limb_position: f32,
    pub limb_speed: [f32; 2],
    pub body_yaw: [f32; 2],
    pub head_yaw: [f32; 2],
    pub pitch: [f32; 2],
    pub age: u32,
    pub visually_swimming: bool,
    pub crouching: bool,
    pub fall_flying: bool,
}

/// One mob, or another player. `gear` is in the game's slot order: main hand, off hand, feet,
/// legs, chest, head, body, saddle.
pub struct Mob {
    pub health: f32,
    pub max_health: f32,
    pub absorption: f32,
    pub baby: bool,
    pub gear: [Option<Gear>; 8],
    /// `Mob.isAggressive()`.
    pub aggressive: bool,
    /// `EnderMan.isCreepy()`.
    pub creepy: bool,
    pub hurt_time: i32,
    pub death_time: i32,
    pub pose: Pose,
    /// The client tick of this copy.
    pub seen: i64,
}

/// What the packets say of an entity and the client API does not.
#[derive(Default)]
struct Synced {
    /// `getAttributeValue` by the attribute's registry index.
    attributes: HashMap<i32, f64>,
    /// `LivingEntity.DATA_LIVING_ENTITY_FLAGS`: 1 using an item, 2 with the off hand.
    living_flags: i8,
    /// The client tick the item in use was started.
    using_since: i64,
    /// The client tick of its last `ClientboundDamageEventPacket`.
    damaged: Option<i64>,
}

thread_local! {
    static SYNCED: RefCell<HashMap<u32, Synced>> = RefCell::default();
    static TICK: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
}

pub fn set_attribute(id: u32, attribute: i32, value: f64) {
    SYNCED.with_borrow_mut(|m| m.entry(id).or_default().attributes.insert(attribute, value));
}

/// The value the server synced for this entity.
pub fn attribute(id: u32, attribute: i32) -> Option<f64> {
    SYNCED.with_borrow(|m| m.get(&id)?.attributes.get(&attribute).copied())
}

pub fn living_flags(id: u32, flags: i8) {
    SYNCED.with_borrow_mut(|m| {
        let s = m.entry(id).or_default();
        if flags & 1 != 0 && s.living_flags & 1 == 0 {
            s.using_since = TICK.get();
        }
        s.living_flags = flags;
    });
}

pub fn note_damage(id: u32) {
    SYNCED.with_borrow_mut(|m| m.entry(id).or_default().damaged = Some(TICK.get()));
}

/// `LivingEntity.getLastDamageSource() != null`: it is forgotten after 40 ticks.
pub fn recently_damaged(e: EntityRef) -> bool {
    SYNCED.with_borrow(|m| m.get(&e.id())?.damaged).is_some_and(|at| TICK.get() - at <= 40)
}

pub(crate) fn tick() {
    TICK.set(TICK.get() + 1);
}

/// The client tick.
pub fn now() -> i64 {
    TICK.get()
}

pub fn forget(id: u32) {
    SYNCED.with_borrow_mut(|m| m.remove(&id));
    MOBS.with_borrow_mut(|m| m.remove(&id));
}

/// `LivingEntity.getTicksUsingItem()` of another entity, counted here as Java's client does.
pub fn ticks_using_item(e: EntityRef) -> i32 {
    let using = SYNCED.with_borrow(|m| m.get(&e.id()).map(|s| (s.living_flags, s.using_since)));
    using.filter(|(flags, _)| flags & 1 != 0).map_or(0, |(_, since)| (TICK.get() - since) as i32)
}

/// `LivingEntity.isBlocking()` of another entity: a shield in use, past its 5 ticks.
pub fn is_blocking(host: &dyn ClientHost, e: EntityRef) -> bool {
    let Some((flags, since)) = SYNCED.with_borrow(|m| m.get(&e.id()).map(|s| (s.living_flags, s.using_since))) else {
        return false;
    };
    let hand = if flags & 2 != 0 { EquipmentSlot::OffHand } else { EquipmentSlot::MainHand };
    flags & 1 != 0
        && TICK.get() - since >= 5
        && equipment(host, e, hand).is_some_and(|s| crate::inv::component(host, &s, "minecraft:blocks_attacks").is_some())
}

thread_local! {
    static MOBS: RefCell<HashMap<u32, Mob>> = RefCell::default();
    /// Dropped items by network id: the client API reads none of them.
    static ITEMS: RefCell<HashMap<u32, Gear>> = RefCell::default();
}

/// The mixin's copy of one dropped item's stack.
pub fn put_item(id: u32, gear: Gear) {
    ITEMS.with_borrow_mut(|m| m.insert(id, gear));
}

/// `ItemEntity.getItem()` with its custom name.
pub fn dropped_item(host: &dyn ClientHost, e: EntityRef) -> Option<(ItemStack, Option<String>)> {
    let gear = ITEMS.with_borrow(|m| m.get(&e.id()).cloned())?;
    Some((gear.stack(host)?, gear.custom_name))
}

/// The mixin's copy of one mob, by network id.
// Who owns what, from the packets: the client API names no owner. `mixin/render/entity_data.rs`
// records it for every entity, at any distance.
thread_local! {
    static SPAWNS: RefCell<HashMap<u32, Spawn>> = RefCell::default();
}

#[derive(Clone, Copy, Default)]
pub struct Spawn {
    pub uuid: u128,
    /// The spawn packet's data: a projectile's owner id.
    pub data: i32,
    /// The uuid of the entity `data` named when this one appeared.
    pub data_uuid: Option<u128>,
    /// `TamableAnimal.DATA_OWNERUUID_ID`.
    pub owner: Option<u128>,
}

pub fn spawned(id: u32, uuid: u128, data: i32) {
    SPAWNS.with_borrow_mut(|m| {
        let data_uuid = u32::try_from(data).ok().and_then(|d| m.get(&d)).map(|s| s.uuid);
        m.insert(id, Spawn { uuid, data, data_uuid, owner: None });
    });
}

/// Index 19 of an entity's data; only a tamable animal's is its owner.
pub fn owner_data(id: u32, owner: Option<u128>) {
    SPAWNS.with_borrow_mut(|m| {
        if let Some(s) = m.get_mut(&id) {
            s.owner = owner;
        }
    });
}

pub fn spawn(id: u32) -> Option<Spawn> {
    SPAWNS.with_borrow(|m| m.get(&id).copied())
}

/// Every entity the server has added, the ones since removed too.
pub fn spawned_ids() -> Vec<u32> {
    let mut ids: Vec<u32> = SPAWNS.with_borrow(|m| m.keys().copied().collect());
    ids.sort_unstable();
    ids
}

/// The id of the entity with this uuid, if the server has sent one.
pub fn id_of(uuid: u128) -> Option<u32> {
    SPAWNS.with_borrow(|m| m.iter().find(|(_, s)| s.uuid == uuid).map(|(id, _)| *id))
}

pub fn put(id: u32, mut mob: Mob) {
    mob.seen = TICK.get();
    MOBS.with_borrow_mut(|m| m.insert(id, mob));
}

pub fn clear() {
    MOBS.with_borrow_mut(HashMap::clear);
    ITEMS.with_borrow_mut(HashMap::clear);
    SPAWNS.with_borrow_mut(HashMap::clear);
    SYNCED.with_borrow_mut(HashMap::clear);
}

fn slot(s: EquipmentSlot) -> usize {
    match s {
        EquipmentSlot::MainHand => 0,
        EquipmentSlot::OffHand => 1,
        EquipmentSlot::Feet => 2,
        EquipmentSlot::Legs => 3,
        EquipmentSlot::Chest => 4,
        EquipmentSlot::Head => 5,
        EquipmentSlot::Saddle => 7,
        _ => 6,
    }
}

/// How a player stands and walks as of its last tick.
pub fn pose(host: &dyn ClientHost, e: EntityRef) -> Option<Pose> {
    if crate::utils::me(host) == Some(e) {
        return crate::game::own_pose();
    }
    read(e, |m| m.pose)
}

fn read<T>(e: EntityRef, f: impl FnOnce(&Mob) -> T) -> Option<T> {
    // inside a tick the game itself is asked, once for each
    if MOBS.with_borrow(|m| m.get(&e.id()).is_none_or(|c| c.seen != TICK.get())) {
        if let Some(mob) = crate::game::mob(e.id()) {
            put(e.id(), mob);
        }
    }
    MOBS.with_borrow(|m| m.get(&e.id()).map(f))
}

/// `Mob.isAggressive()`.
pub fn aggressive(e: EntityRef) -> bool {
    read(e, |m| m.aggressive).unwrap_or(false)
}

/// `EnderMan.isCreepy()`.
pub fn creepy(e: EntityRef) -> bool {
    read(e, |m| m.creepy).unwrap_or(false)
}

/// `LivingEntity.getHealth()`; None for what is not living.
pub fn health(host: &dyn ClientHost, e: EntityRef) -> Option<f32> {
    read(e, |m| m.health).or_else(|| host.living(e)?.health(host))
}

pub fn max_health(host: &dyn ClientHost, e: EntityRef) -> Option<f32> {
    read(e, |m| m.max_health).or_else(|| host.living(e)?.max_health(host))
}

pub fn absorption(host: &dyn ClientHost, e: EntityRef) -> f32 {
    read(e, |m| m.absorption).or_else(|| host.living(e)?.absorption(host)).unwrap_or(0.0)
}

pub fn baby(host: &dyn ClientHost, e: EntityRef) -> bool {
    read(e, |m| m.baby).or_else(|| host.living(e)?.baby(host)).unwrap_or(false)
}

/// `Entity instanceof LivingEntity`, for mobs and players.
pub fn is_living(host: &dyn ClientHost, e: EntityRef) -> bool {
    read(e, |_| ()).is_some() || host.living(e).is_some()
}

/// `LivingEntity.getItemBySlot`.
pub fn equipment(host: &dyn ClientHost, e: EntityRef, s: EquipmentSlot) -> Option<ItemStack> {
    match read(e, |m| m.gear[slot(s)].clone()) {
        Some(gear) => gear?.stack(host),
        None => host.living(e)?.equipment(host, s),
    }
}

/// The custom name of an item a mob holds or wears.
pub fn equipment_name(e: EntityRef, s: EquipmentSlot) -> Option<String> {
    read(e, |m| m.gear[slot(s)].as_ref().and_then(|g| g.custom_name.clone())).flatten()
}
