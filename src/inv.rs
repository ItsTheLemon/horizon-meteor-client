//! `utils.player.InvUtils`, `FindItemResult` and `SlotUtils`. Clicks go through the game's own
//! menu prediction; the selected hotbar slot through `native/remote.rs`.
use crate::interact;
use mod_api::{ClientHost, EquipmentSlot, Hand, Identifier, ItemKey, ItemStack, MenuClick, MenuRef, MouseButton, SwapWith};
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

pub const HOTBAR_START: i32 = 0;
pub const HOTBAR_END: i32 = 8;
pub const MAIN_START: i32 = 9;
pub const MAIN_END: i32 = 35;
pub const OFFHAND: i32 = 40;

static PREVIOUS: AtomicI32 = AtomicI32::new(-1);

/// `FindItemResult`.
#[derive(Clone, Copy, Debug)]
pub struct Found {
    pub slot: i32,
    pub count: u32,
}

impl Found {
    pub fn found(self) -> bool {
        self.slot != -1
    }
    pub fn is_offhand(self) -> bool {
        self.slot == OFFHAND
    }
    pub fn is_hotbar(self) -> bool {
        (HOTBAR_START..=HOTBAR_END).contains(&self.slot)
    }
    pub fn is_main(self) -> bool {
        (MAIN_START..=MAIN_END).contains(&self.slot)
    }
    /// `getHand()`.
    pub fn hand(self, host: &dyn ClientHost) -> Option<Hand> {
        if self.slot == OFFHAND {
            Some(Hand::Off)
        } else {
            (self.slot == selected(host)).then_some(Hand::Main)
        }
    }
}

pub fn key(host: &dyn ClientHost, id: &str) -> Option<ItemKey> {
    Identifier::parse(id).ok().and_then(|i| host.item_key(&i))
}

thread_local! {
    static IDS: std::cell::RefCell<std::collections::HashMap<ItemKey, String>> = Default::default();
}

/// The registry id of an item.
pub fn id_of(host: &dyn ClientHost, item: ItemKey) -> Option<String> {
    IDS.with_borrow_mut(|ids| {
        if ids.is_empty() {
            *ids = host.item_ids().into_iter().filter_map(|i| Some((host.item_key(&i)?, i.to_string()))).collect();
        }
        ids.get(&item).cloned()
    })
}

/// `ItemStack.is(item)`.
pub fn is(host: &dyn ClientHost, stack: Option<&ItemStack>, id: &str) -> bool {
    stack.is_some_and(|s| key(host, id) == Some(s.item()))
}

pub fn selected(host: &dyn ClientHost) -> i32 {
    host.local_selected_slot().map_or(0, i32::from)
}

/// `Inventory.getItem(index)`: 0-35 main, 36-39 armor (feet first), 40 off hand.
pub fn stack(host: &dyn ClientHost, index: i32) -> Option<ItemStack> {
    match index {
        0..=35 => host.local_inventory()?.get(index as usize)?.clone(),
        OFFHAND => host.local_held_stack(Hand::Off),
        36..=39 => {
            let slot = [EquipmentSlot::Feet, EquipmentSlot::Legs, EquipmentSlot::Chest, EquipmentSlot::Head][(index - 36) as usize];
            let me = crate::utils::player_entity(host)?;
            host.living(me)?.equipment(host, slot)
        }
        _ => None,
    }
}

pub fn main_hand(host: &dyn ClientHost) -> Option<ItemStack> {
    stack(host, selected(host))
}

pub fn off_hand(host: &dyn ClientHost) -> Option<ItemStack> {
    stack(host, OFFHAND)
}

/// `InvUtils.find(isGood, start, end)`, both ends included. An empty slot is `None`.
pub fn find_range(host: &dyn ClientHost, good: &dyn Fn(Option<&ItemStack>) -> bool, start: i32, end: i32) -> Found {
    let mut found = Found { slot: -1, count: 0 };
    for i in start..=end {
        let stack = stack(host, i);
        if good(stack.as_ref()) {
            if found.slot == -1 {
                found.slot = i;
            }
            found.count += stack.map_or(0, |s| s.count());
        }
    }
    found
}

pub fn find(host: &dyn ClientHost, good: &dyn Fn(Option<&ItemStack>) -> bool) -> Found {
    // Java's goes on through the body armour and saddle slots and one past them, all empty here
    find_range(host, good, 0, OFFHAND + 3)
}

/// `findInHotbar`: the off hand, then the main hand, then the hotbar.
pub fn find_in_hotbar(host: &dyn ClientHost, good: &dyn Fn(Option<&ItemStack>) -> bool) -> Found {
    for index in [OFFHAND, selected(host)] {
        let stack = stack(host, index);
        if good(stack.as_ref()) {
            return Found { slot: index, count: stack.map_or(0, |s| s.count()) };
        }
    }
    find_range(host, good, HOTBAR_START, HOTBAR_END)
}

/// `InvUtils.swap(slot, swapBack)`.
pub fn swap(host: &dyn ClientHost, slot: i32, swap_back: bool) -> bool {
    swap_from(selected(host), slot, swap_back)
}

/// [`swap`] where there is no host: `selected` is the slot held now.
pub fn swap_from(selected: i32, slot: i32, swap_back: bool) -> bool {
    if slot == OFFHAND {
        return true;
    }
    if !(0..=8).contains(&slot) {
        return false;
    }
    if swap_back && PREVIOUS.load(Relaxed) == -1 {
        PREVIOUS.store(selected, Relaxed);
    } else if !swap_back {
        PREVIOUS.store(-1, Relaxed);
    }
    interact::select_slot(slot as u8);
    true
}

pub fn swap_back(host: &dyn ClientHost) -> bool {
    let previous = PREVIOUS.load(Relaxed);
    if previous == -1 {
        return false;
    }
    let done = swap(host, previous, false);
    PREVIOUS.store(-1, Relaxed);
    done
}

pub fn previous_slot() -> i32 {
    PREVIOUS.load(Relaxed)
}

/// `mc.player.containerMenu`.
pub fn menu(host: &dyn ClientHost) -> Option<MenuRef> {
    host.local_player()?.container_menu(host)
}

/// The open menu is the player's own (`InventoryMenu`). The client's menu handle reports no
/// container id, so without one the screen says whether another menu is open.
pub fn is_inventory_menu(host: &dyn ClientHost) -> bool {
    // on the client a menu has no `container_id`; only the player's own and a mount's have no kind,
    // and a mount's never has 46 slots
    menu(host).is_some_and(|m| m.kind(host) == Some(None) && m.slot_count(host) == Some(46))
}

/// `SlotUtils.indexToId` in the open menu: every container menu ends with the 27 main slots and
/// the hotbar; the player's own menu also has armor and the off hand.
pub fn slot_id(host: &dyn ClientHost, index: i32) -> Option<usize> {
    let menu = menu(host)?;
    let count = menu.slot_count(host)? as i32;
    let id = if is_inventory_menu(host) {
        match index {
            0..=8 => 36 + index,
            36..=39 => 5 + (39 - index),
            OFFHAND => 45,
            9..=35 => index,
            _ => return None,
        }
    } else {
        match index {
            0..=8 => count - 9 + index,
            9..=35 => count - 36 + (index - 9),
            _ => return None,
        }
    };
    (id >= 0).then_some(id as usize)
}

pub fn click(host: &mut dyn ClientHost, clicks: &[MenuClick]) -> bool {
    menu(host).is_some_and(|m| m.click(host, clicks))
}

fn carried(host: &dyn ClientHost) -> bool {
    menu(host).and_then(|m| m.carried(host)).flatten().is_some()
}

fn pickup(slot: usize) -> MenuClick {
    MenuClick::Pickup { slot: Some(slot), button: MouseButton::Left }
}

/// `move().fromId(from).toId(to)`: pick up, put down, and put a swapped-out stack back.
pub fn move_ids(host: &mut dyn ClientHost, from: usize, to: usize) {
    let empty = !carried(host);
    click(host, &[pickup(from)]);
    click(host, &[pickup(to)]);
    if empty && carried(host) {
        click(host, &[pickup(from)]);
    }
}

/// `move().from(from).to(to)`.
pub fn move_(host: &mut dyn ClientHost, from: i32, to: i32) {
    if let (Some(from), Some(to)) = (slot_id(host, from), slot_id(host, to)) {
        move_ids(host, from, to);
    }
}

/// `quickSwap().fromId(hotbar).toId(slot)`: swaps a menu slot with a hotbar slot.
pub fn quick_swap(host: &mut dyn ClientHost, hotbar: u8, slot: usize) {
    let with = if i32::from(hotbar) == OFFHAND { SwapWith::Offhand } else { SwapWith::Hotbar(hotbar) };
    click(host, &[MenuClick::Swap { slot, with }]);
}

pub fn shift_click_id(host: &mut dyn ClientHost, slot: usize) {
    click(host, &[MenuClick::QuickMove { slot }]);
}

/// `shiftClick().slot(index)`.
pub fn shift_click(host: &mut dyn ClientHost, index: i32) {
    if let Some(id) = slot_id(host, index) {
        shift_click_id(host, id);
    }
}

/// `drop().slot(index)` (whole stack) or `dropOne()`.
pub fn drop_slot(host: &mut dyn ClientHost, index: i32, whole_stack: bool) {
    if let Some(slot) = slot_id(host, index) {
        click(host, &[MenuClick::Throw { slot, whole_stack }]);
    }
}

/// `dropHand()`: the cursor's stack, outside the window.
pub fn drop_carried(host: &mut dyn ClientHost) {
    if carried(host) {
        click(host, &[MenuClick::Pickup { slot: None, button: MouseButton::Left }]);
    }
}

static OFFHAND_LOCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `AutoTotem.isLocked()`; AutoTotem says so here each tick, and clears it when switched off.
pub fn offhand_locked() -> bool {
    OFFHAND_LOCKED.load(Relaxed)
}

pub fn set_offhand_locked(locked: bool) {
    OFFHAND_LOCKED.store(locked, Relaxed);
}

/// `FoodProperties` as a stack carries them.
#[derive(Clone, Copy, Debug)]
pub struct Food {
    pub nutrition: i32,
    pub saturation: f32,
    pub can_always_eat: bool,
}

/// `Utils.isFood(item)`: food that can be consumed (a bucket of fish cannot).
pub fn is_food(host: &dyn ClientHost, item: ItemKey) -> bool {
    host.item_default_component(item, "minecraft:food").is_some()
        && host.item_default_component(item, "minecraft:consumable").is_some()
}

/// `stack.get(DataComponents.FOOD)`.
pub fn food(host: &dyn ClientHost, stack: &ItemStack) -> Option<Food> {
    let mod_api::Tag::Compound(c) = component(host, stack, "minecraft:food")? else { return None };
    let number = |name: &str| {
        c.iter().find(|(k, _)| k.to_string_lossy() == name).map_or(0.0, |(_, v)| match v {
            mod_api::Tag::Byte(n) => f64::from(*n),
            mod_api::Tag::Short(n) => f64::from(*n),
            mod_api::Tag::Int(n) => f64::from(*n),
            mod_api::Tag::Long(n) => *n as f64,
            mod_api::Tag::Float(n) => f64::from(f32::from_bits(*n)),
            mod_api::Tag::Double(n) => f64::from_bits(*n),
            _ => 0.0,
        })
    };
    Some(Food {
        nutrition: number("nutrition") as i32,
        saturation: number("saturation") as f32,
        can_always_eat: number("can_always_eat") != 0.0,
    })
}

/// `ItemStack.isStackable()`.
pub fn is_stackable(host: &dyn ClientHost, stack: &ItemStack) -> bool {
    let max = match component(host, stack, "minecraft:max_stack_size") {
        Some(mod_api::Tag::Int(n)) => n.max(0) as u32,
        _ => host.max_stack_size(stack.item()).unwrap_or(1),
    };
    max > 1 && stack.damage() == 0
}

/// `Utils.hasEnchantment`.
pub fn has_enchantment(stack: &ItemStack, id: &str) -> bool {
    fn has(tag: &mod_api::Tag, id: &str) -> bool {
        match tag {
            mod_api::Tag::Compound(c) => c.iter().any(|(k, v)| k.to_string_lossy() == id || has(v, id)),
            _ => false,
        }
    }
    let Some(components) = stack.components() else { return false };
    components.as_nbt().iter().any(|(k, v)| k.to_string_lossy() == "minecraft:enchantments" && has(v, id))
}

pub fn max_damage(host: &dyn ClientHost, stack: &ItemStack) -> u32 {
    let custom = stack.components().and_then(|c| {
        c.as_nbt().iter().find(|(k, _)| k.to_string_lossy() == "minecraft:max_damage").and_then(|(_, v)| match v {
            mod_api::Tag::Int(n) => Some(*n as u32),
            _ => None,
        })
    });
    custom.or_else(|| host.max_damage(stack.item())).unwrap_or(0)
}

/// `Utils.getEnchantments`: a book's stored ones, else the stack's own.
pub fn enchantments(stack: &ItemStack) -> Vec<(String, u32)> {
    let stored = stack.stored_enchantments();
    if stored.is_empty() { stack.enchantments() } else { stored }
}

/// `Utils.getEnchantmentLevel`.
pub fn enchantment_level(stack: Option<&ItemStack>, id: &str) -> u32 {
    stack.and_then(|s| enchantments(s).into_iter().find(|e| e.0 == id)).map_or(0, |e| e.1)
}

/// `stack.get(component)`: the stack's own, else its item's default. None when it was removed.
pub fn component(host: &dyn ClientHost, stack: &ItemStack, id: &str) -> Option<mod_api::Tag> {
    if let Some(patch) = stack.components() {
        for (k, v) in patch.as_nbt().iter() {
            let k = k.to_string_lossy();
            if k == id {
                return Some(v.clone());
            }
            if k.strip_prefix('!') == Some(id) {
                return None;
            }
        }
    }
    host.item_default_component(stack.item(), id)
}

/// `PotionContents.getAllEffects()`: the potion's effects, then the stack's own.
pub fn potion_effects(host: &dyn ClientHost, stack: &ItemStack) -> Vec<String> {
    use mod_api::Tag;
    let text = |t: &Tag| if let Tag::String(s) = t { Some(s.to_string_lossy().to_string()) } else { None };
    let contents = match component(host, stack, "minecraft:potion_contents") {
        Some(Tag::Compound(c)) => c,
        Some(potion) => return text(&potion).map(|p| crate::game::potion_effects(&p)).unwrap_or_default(),
        None => return Vec::new(),
    };
    let field = |name: &str| contents.iter().find(|(k, _)| k.to_string_lossy() == name).map(|(_, v)| v);
    let mut out = field("potion").and_then(text).map(|p| crate::game::potion_effects(&p)).unwrap_or_default();
    if let Some(Tag::List(own)) = field("custom_effects") {
        for effect in own.iter() {
            let Tag::Compound(effect) = effect else { continue };
            out.extend(effect.iter().find(|(k, _)| k.to_string_lossy() == "id").and_then(|(_, v)| text(v)));
        }
    }
    out
}

/// `itemStack.is(ItemTags.X)`.
pub fn in_tag(host: &dyn ClientHost, stack: Option<&ItemStack>, tag: &str) -> bool {
    let Some(stack) = stack else { return false };
    let tags = host.tags();
    let key = Identifier::parse(tag).ok().and_then(|t| tags.key(&t));
    key.and_then(|k| tags.is_in_tag(stack.item(), k)).unwrap_or(false)
}

/// `getMaxDamage() - getDamageValue()`; None when the item takes no damage.
pub fn durability_left(host: &dyn ClientHost, stack: &ItemStack) -> Option<i32> {
    Some(max_damage(host, stack)).filter(|m| *m > 0).map(|m| m as i32 - stack.damage() as i32)
}

/// `InvUtils.find(items...)`.
pub fn find_item(host: &dyn ClientHost, ids: &[&str]) -> Found {
    let keys: Vec<ItemKey> = ids.iter().filter_map(|i| key(host, i)).collect();
    find(host, &|s| s.is_some_and(|s| keys.contains(&s.item())))
}

/// `findInHotbar(items...)`.
pub fn find_item_in_hotbar(host: &dyn ClientHost, ids: &[&str]) -> Found {
    let keys: Vec<ItemKey> = ids.iter().filter_map(|i| key(host, i)).collect();
    find_in_hotbar(host, &|s| s.is_some_and(|s| keys.contains(&s.item())))
}
