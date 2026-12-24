//! Calls into the game for the player modules, beside [`crate::interact::Ops`]: compiled inside the
//! game's `game::remote` module from `native/player.rs`. Good inside a tick, and inside the game
//! events that arm it (`start_breaking`...), where no `ClientHost` is at hand.
use std::cell::{Cell, RefCell};

pub struct Ops {
    /// `Minecraft.startUseItem()`.
    pub start_use: fn(*mut ()),
    /// `Minecraft.startAttack()`.
    pub start_attack: fn(*mut ()),
    /// `KeyMapping.setDown` by vanilla name (`key.attack`), and `isDown` of the attack and use keys.
    pub set_key: fn(*mut (), &str, bool),
    pub key_down: fn(*mut (), &str) -> bool,
    pub miss_time: fn(*mut ()) -> i32,
    pub set_miss_time: fn(*mut (), i32),
    /// `gameMode.useItem(player, hand)`, off hand or not.
    pub use_item: fn(*mut (), bool) -> bool,
    pub selected: fn(*mut ()) -> u8,
    pub creative: fn(*mut ()) -> bool,
    pub food_level: fn(*mut ()) -> i32,
    /// The player's own effect by id: ticks left (-1 for ever), amplifier, `showIcon`.
    pub effect: fn(*mut (), &str) -> Option<(i32, i32, bool)>,
    pub block_name: fn(*mut (), [i32; 3]) -> String,
    pub block_in_tag: fn(*mut (), &str, &str) -> bool,
    pub item_in_tag: fn(*mut (), &str, &str) -> bool,
    /// Everything `AutoTool` asks of the stack in an inventory slot against a block.
    pub tool_facts: fn(*mut (), u8, &str) -> Option<ToolFacts>,
    /// `player.addEffect` (hidden particles and icon) and `removeEffect`, on this client only.
    pub add_effect: fn(*mut (), &str, i32, i32),
    pub remove_effect: fn(*mut (), &str),
    /// `MultiPlayerGameMode.destroyProgress`.
    pub set_destroy_progress: fn(*mut (), f32),
    /// `yHeadRot` and `yBodyRot`.
    pub set_body_yaw: fn(*mut (), f32),
    /// `PlayerUtils.isMoving()`: `zza` or `xxa` is not zero.
    pub moving: fn(*mut ()) -> bool,
}

/// A stack as a tool for one block.
#[derive(Clone, Debug, Default)]
pub struct ToolFacts {
    pub item: String,
    pub damage: i32,
    pub max_damage: i32,
    /// `isCorrectToolForDrops`, `getDestroySpeed`.
    pub correct: bool,
    pub speed: f32,
    pub enchantments: Vec<(String, u32)>,
    /// In the axes, hoes, pickaxes or shovels tag.
    pub digger: bool,
}

impl ToolFacts {
    /// `Utils.getEnchantmentLevel`.
    pub fn level(&self, id: &str) -> u32 {
        self.enchantments.iter().find(|(e, _)| e == id).map_or(0, |(_, l)| *l)
    }
}

type Armed = Option<(*mut (), &'static Ops)>;

thread_local! {
    static ARMED: Cell<Armed> = const { Cell::new(None) };
    static RIGHT_CLICK: Cell<bool> = const { Cell::new(false) };
    static KEYS_SET: Cell<bool> = const { Cell::new(false) };
    static SOON: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(Vec::new()) };
}

/// Swaps the table in; the caller puts back what it returns.
pub fn arm(armed: Armed) -> Armed {
    ARMED.replace(armed)
}

pub fn call<R>(f: impl FnOnce(*mut (), &'static Ops) -> R) -> Option<R> {
    ARMED.get().map(|(game, ops)| f(game, ops))
}

/// `Utils.rightClick()`: `startUseItem` once this (or the next) tick's `TickEvent.Pre` is over.
pub fn right_click() {
    RIGHT_CLICK.set(true);
}

/// After `TickEvent.Pre`.
pub fn run_right_click() {
    if RIGHT_CLICK.replace(false) {
        call(|g, o| (o.start_use)(g));
    }
}

/// `Utils.leftClick()`.
pub fn left_click() {
    call(|g, o| {
        if (o.miss_time)(g) == 10000 {
            (o.set_miss_time)(g, 0);
        }
        (o.set_key)(g, "key.attack", true);
        (o.start_attack)(g);
        (o.set_key)(g, "key.attack", false);
    });
}

pub fn set_key(key: &str, down: bool) {
    if call(|g, o| (o.set_key)(g, key, down)).is_some() {
        KEYS_SET.set(true);
    }
}

pub fn key_down(key: &str) -> bool {
    call(|g, o| (o.key_down)(g, key)).unwrap_or(false)
}

/// Whether a module moved a key since the last ask. Vanilla reads the attack and use keys again
/// after the tick's clicks; Horizon holds what it read before them (`client_click_input`).
pub fn take_keys_set() -> bool {
    KEYS_SET.replace(false)
}

pub fn use_item(offhand: bool) -> bool {
    call(|g, o| (o.use_item)(g, offhand)).unwrap_or(false)
}

pub fn selected() -> i32 {
    call(|g, o| i32::from((o.selected)(g))).unwrap_or(0)
}

pub fn creative() -> bool {
    call(|g, o| (o.creative)(g)).unwrap_or(false)
}

pub fn food_level() -> i32 {
    call(|g, o| (o.food_level)(g)).unwrap_or(20)
}

pub fn effect(id: &str) -> Option<(i32, i32, bool)> {
    call(|g, o| (o.effect)(g, id)).flatten()
}

pub fn block_name(pos: [i32; 3]) -> String {
    call(|g, o| (o.block_name)(g, pos)).unwrap_or_default()
}

pub fn block_in_tag(tag: &str, block: &str) -> bool {
    call(|g, o| (o.block_in_tag)(g, tag, block)).unwrap_or(false)
}

pub fn item_in_tag(tag: &str, item: &str) -> bool {
    call(|g, o| (o.item_in_tag)(g, tag, item)).unwrap_or(false)
}

pub fn tool_facts(slot: u8, block: &str) -> Option<ToolFacts> {
    call(|g, o| (o.tool_facts)(g, slot, block)).flatten()
}

/// Runs `f` now, or at the next tick's start when no table is armed (a module toggled by its key).
pub fn soon(f: impl FnOnce() + 'static) {
    if ARMED.get().is_some() {
        f();
    } else {
        SOON.with_borrow_mut(|s| s.push(Box::new(f)));
    }
}

/// First in a tick.
pub fn run_soon() {
    for f in SOON.take() {
        f();
    }
}

pub fn add_effect(id: &str, duration: i32, amplifier: i32) {
    call(|g, o| (o.add_effect)(g, id, duration, amplifier));
}

pub fn remove_effect(id: &str) {
    call(|g, o| (o.remove_effect)(g, id));
}

pub fn set_destroy_progress(progress: f32) {
    call(|g, o| (o.set_destroy_progress)(g, progress));
}

pub fn set_body_yaw(yaw: f32) {
    call(|g, o| (o.set_body_yaw)(g, yaw));
}

pub fn moving() -> bool {
    call(|g, o| (o.moving)(g)).unwrap_or(false)
}
