//! `systems.modules.misc.InventoryTweaks`, `utils.player.InventorySorter` and their mixins
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Keybind, ListOf, Setting, Settings, boolean, int, keybind, list};
use crate::{interact, inv, modules, utils};
use mod_api::{ClientHost, Flow, ItemKey, ItemStack, MenuClick, MenuRef, MenuSlotKind, MouseButton, ScreenView, ScreenWidget, Text};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

crate::meteor_enum!(enum ListMode { Whitelist => "Whitelist", Blacklist => "Blacklist", None => "None" });

struct Values {
    mouse_drag_item_move: Setting<bool>,
    x_carry: Setting<bool>,
    uncap_bundle_scrolling: Setting<bool>,
    frame_input: Setting<bool>,
    sorting_enabled: Setting<bool>,
    sorting_key: Setting<Keybind>,
    sorting_delay: Setting<i32>,
    disable_in_creative: Setting<bool>,
    anti_drop_items: Setting<Vec<String>>,
    anti_item_frame: Setting<bool>,
    anti_drop_override_bind: Setting<Keybind>,
    auto_drop_items: Setting<Vec<String>>,
    auto_drop_exclude_equipped: Setting<bool>,
    auto_drop_exclude_hotbar: Setting<bool>,
    auto_drop_only_full_stacks: Setting<bool>,
    steal_screens: Setting<Vec<String>>,
    buttons: Setting<bool>,
    steal_drop: Setting<bool>,
    drop_backwards: Setting<bool>,
    dump_filter: Setting<ListMode>,
    dump_items: Setting<Vec<String>>,
    steal_filter: Setting<ListMode>,
    steal_items: Setting<Vec<String>>,
    auto_steal: Setting<bool>,
    auto_dump: Setting<bool>,
    auto_steal_delay: Setting<i32>,
    auto_steal_init_delay: Setting<i32>,
    auto_steal_random_delay: Setting<i32>,
}

struct InventoryTweaks {
    v: Rc<Values>,
    sorter: Option<Sorter>,
}

/// What was asked for where the menu cannot be clicked; the next frame does it.
enum Ask {
    /// The sorting key: the cursor holds a stack, and the hovered slot.
    Sort(bool, Option<usize>),
    Move { steal: bool },
    /// `InventoryEvent` for the open menu.
    Opened,
    /// XCarry was switched off.
    Close,
    CheckAutoSteal,
}

thread_local! {
    static VALUES: RefCell<Option<Rc<Values>>> = const { RefCell::new(None) };
    static ASKED: RefCell<Vec<Ask>> = const { RefCell::new(Vec::new()) };
    static MOVES: RefCell<Vec<Moving>> = const { RefCell::new(Vec::new()) };
    /// Slots to throw from while the server sees the player look back.
    static BACKWARDS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static SORTING: Cell<bool> = const { Cell::new(false) };
    static INV_OPENED: Cell<bool> = const { Cell::new(false) };
}

/// Whether XCarry kept the server from closing the inventory.
pub fn keeps_grid() -> bool {
    INV_OPENED.get() && modules::is_active("inventory-tweaks")
}

fn ask(a: Ask) {
    ASKED.with_borrow_mut(|l| l.push(a));
}

pub fn register() {
    modules::add(
        Info::new(Category::Misc, "inventory-tweaks", "Various inventory related utilities."),
        |settings| {
            let v = Rc::new(Values::new(settings));
            VALUES.set(Some(v.clone()));
            InventoryTweaks { v, sorter: None }
        },
    );
}

impl Values {
    fn new(settings: &Settings) -> Self {
        let general = settings.default_group();
        let sorting = settings.group("Sorting");
        let anti_drop = settings.group("Anti Drop");
        let auto_drop = settings.group("Auto Drop");
        let steal_dump = settings.group("Steal and Dump");
        let auto_steal_group = settings.group("Auto Steal");

        let sorting_enabled =
            sorting.add(boolean("sorting-enabled", "Automatically sorts stacks in inventory.", true));
        let steal_drop = Cell::new(None);
        let visible = |on: &Setting<bool>| {
            let on = on.clone();
            move || on.get()
        };
        Values {
            mouse_drag_item_move: general.add(boolean(
                "mouse-drag-item-move",
                "Moving mouse over items while holding shift will transfer it to the other container.",
                true,
            )),
            x_carry: general.add(
                boolean("xcarry", "Allows you to store four extra item stacks in your crafting grid.", true)
                    .on_changed(|on| {
                        if !*on {
                            ask(Ask::Close);
                        }
                    }),
            ),
            uncap_bundle_scrolling: general.add(boolean(
                "uncap-bundle-scrolling",
                "Whether to uncap the bundle scrolling feature to let you select any item.",
                true,
            )),
            frame_input: general.add(boolean(
                "frame-input-handling",
                "Changes input handling to work every frame instead of every tick. A very minor effect but may\nmake inputs feel smoother, especially in laggy environments. Will flag anticheats that check packet order (Grim).",
                false,
            )),
            sorting_key: sorting.add(
                keybind("sorting-key", "Key to trigger the sort.", Keybind::key("key.mouse.middle"))
                    .visible(visible(&sorting_enabled)),
            ),
            sorting_delay: sorting.add(
                int("sorting-delay", "Delay in ticks between moving items when sorting.", 1)
                    .min(0)
                    .visible(visible(&sorting_enabled)),
            ),
            disable_in_creative: sorting.add(
                boolean("disable-in-creative", "Disables the inventory sorter when in creative mode.", true)
                    .visible(visible(&sorting_enabled)),
            ),
            sorting_enabled,
            anti_drop_items: anti_drop.add(list(
                ListOf::Item,
                "anti-drop-items",
                "Items to prevent dropping. Doesn't work in creative inventory screen.",
                &[],
            )),
            anti_item_frame: anti_drop.add(boolean(
                "item-frames",
                "Prevent anti-drop items from being placed in item frames or pots",
                true,
            )),
            anti_drop_override_bind: anti_drop.add(keybind(
                "override-bind",
                "Hold this bind to temporarily bypass anti-drop",
                Keybind::none(),
            )),
            auto_drop_items: auto_drop.add(list(ListOf::Item, "auto-drop-items", "Items to drop.", &[])),
            auto_drop_exclude_equipped: auto_drop.add(boolean(
                "exclude-equipped",
                "Whether or not to drop items equipped in armor slots.",
                true,
            )),
            auto_drop_exclude_hotbar: auto_drop.add(boolean(
                "exclude-hotbar",
                "Whether or not to drop items from your hotbar.",
                false,
            )),
            auto_drop_only_full_stacks: auto_drop.add(boolean(
                "only-full-stacks",
                "Only drops the items if the stack is full.",
                false,
            )),
            steal_screens: steal_dump.add(list(
                ListOf::ScreenHandler,
                "steal-screens",
                "Select the screens to display buttons and auto steal.",
                &["minecraft:generic_9x3", "minecraft:generic_9x6"],
            )),
            buttons: steal_dump.add(boolean(
                "inventory-buttons",
                "Shows steal and dump buttons in container guis.",
                true,
            )),
            steal_drop: {
                let s = steal_dump.add(boolean(
                    "steal-drop",
                    "Drop items to the ground instead of stealing them.",
                    false,
                ));
                steal_drop.set(Some(s.clone()));
                s
            },
            drop_backwards: {
                let on = steal_drop.take();
                steal_dump.add(
                    boolean("drop-backwards", "Drop items behind you.", false)
                        .visible(move || on.as_ref().is_some_and(Setting::get)),
                )
            },
            dump_filter: steal_dump.add(ListMode::setting("dump-filter", "Dump mode.", ListMode::None)),
            dump_items: steal_dump.add(list(ListOf::Item, "dump-items", "Items to dump.", &[])),
            steal_filter: steal_dump.add(ListMode::setting("steal-filter", "Steal mode.", ListMode::None)),
            steal_items: steal_dump.add(list(ListOf::Item, "steal-items", "Items to steal.", &[])),
            auto_steal: auto_steal_group.add(
                boolean(
                    "auto-steal",
                    "Automatically removes all possible items when you open a container.",
                    false,
                )
                .on_changed(|_| ask(Ask::CheckAutoSteal)),
            ),
            auto_dump: auto_steal_group.add(
                boolean(
                    "auto-dump",
                    "Automatically dumps all possible items when you open a container.",
                    false,
                )
                .on_changed(|_| ask(Ask::CheckAutoSteal)),
            ),
            auto_steal_delay: auto_steal_group.add(
                int("delay", "The minimum delay between stealing the next stack in milliseconds.", 20)
                    .slider_max(1000),
            ),
            auto_steal_init_delay: auto_steal_group.add(
                int(
                    "initial-delay",
                    "The initial delay before stealing in milliseconds. 0 to use normal delay instead.",
                    50,
                )
                .slider_max(1000),
            ),
            auto_steal_random_delay: auto_steal_group.add(
                int("random", "Randomly adds a delay of up to the specified time in milliseconds.", 50)
                    .min(0)
                    .slider_max(1000),
            ),
        }
    }

    fn sleep_time(&self) -> i32 {
        let random = self.auto_steal_random_delay.get();
        self.auto_steal_delay.get() + if random > 0 { utils::random_int(0, random) } else { 0 }
    }
}

// What the mixins ask

fn module() -> Option<Rc<Module>> {
    modules::get("inventory-tweaks").filter(|m| m.active.get())
}

fn on(setting: impl Fn(&Values) -> bool) -> bool {
    module().is_some() && VALUES.with_borrow(|v| v.as_ref().is_some_and(|v| setting(v)))
}

pub fn mouse_drag_item_move() -> bool {
    on(|v| v.mouse_drag_item_move.get()) && utils::key_down("key.mouse.left")
}

pub fn uncap_bundle_scrolling() -> bool {
    on(|v| v.uncap_bundle_scrolling.get())
}

pub fn frame_input() -> bool {
    on(|v| v.frame_input.get())
}

fn kept(v: &Values, item: &str) -> bool {
    !v.anti_drop_override_bind.with(Keybind::is_pressed) && v.anti_drop_items.with(|l| l.iter().any(|i| i == item))
}

/// `DropItemsEvent`; true cancels it.
pub fn drop_item(item: &str) -> bool {
    module().is_some_and(|m| m.subscribed.get()) && on(|v| kept(v, item))
}

/// `InteractEntityEvent` with an item frame and `InteractBlockEvent` with a decorated pot.
pub fn put_item(item: &str) -> bool {
    module().is_some_and(|m| m.subscribed.get()) && on(|v| v.anti_item_frame.get() && kept(v, item))
}

// Steal and dump

fn can_steal(v: &Values, kind: Option<&str>) -> bool {
    kind.is_some_and(|k| v.steal_screens.with(|l| l.iter().any(|s| s == k)))
}

/// `AbstractContainerScreenMixin.onInit`
pub fn widgets(screen: &ScreenView<'_>, widgets: &mut Vec<ScreenWidget>) {
    if screen.id != "inventory" || !on(|v| v.buttons.get() && can_steal(v, screen.menu)) {
        return;
    }
    let [x, y, ..] = screen.rect;
    widgets.push(ScreenWidget::button("steal", Text::literal("Steal"), [x, y - 22.0, 40.0, 20.0]));
    widgets.push(ScreenWidget::button("dump", Text::literal("Dump"), [x + 42.0, y - 22.0, 40.0, 20.0]));
}

pub fn widget_click(id: &str) -> Option<bool> {
    let steal = match id {
        "steal" => true,
        "dump" => false,
        _ => return None,
    };
    ask(Ask::Move { steal });
    Some(true)
}

/// `InventoryEvent` for the open menu
pub fn inventory() {
    if module().is_some_and(|m| m.subscribed.get()) {
        ask(Ask::Opened);
    }
}

/// `moveSlots`, which sleeps between stacks on a thread of its own.
struct Moving {
    /// The client's menus tell no container id; the handle holds it.
    container: MenuRef,
    slot: usize,
    end: usize,
    steal: bool,
    initial: bool,
    clock: Instant,
    due: Option<Instant>,
    /// The menu's items as last seen: Java keeps the menu it was given.
    items: Vec<Option<ItemKey>>,
}

/// `SlotUtils.indexToId(MAIN_START)` in a menu that is not the player's own.
fn main_start(host: &dyn ClientHost, menu: MenuRef, kind: Option<&str>) -> Option<usize> {
    match kind {
        Some("minecraft:crafter_3x3") => Some(9),
        Some("minecraft:lectern") => None,
        None => Some(9),
        _ => menu.slot_count(host)?.checked_sub(36),
    }
}

fn start_moving(host: &dyn ClientHost, steal: bool) {
    let Some(menu) = inv::menu(host) else { return };
    let kind = menu.kind(host).flatten();
    let Some(main) = main_start(host, menu, kind.as_deref()) else { return };
    let initial = VALUES.with_borrow(|v| v.as_ref().is_some_and(|v| v.auto_steal_init_delay.get() != 0));
    let (slot, end) = if steal { (0, main) } else { (main, main + 4 * 9) };
    let moving = Moving {
        container: menu,
        slot,
        end,
        steal,
        initial,
        clock: Instant::now(),
        due: None,
        items: Vec::new(),
    };
    MOVES.with_borrow_mut(|l| l.push(moving));
}

impl Moving {
    fn wanted(&self, host: &dyn ClientHost, v: &Values) -> bool {
        let Some(Some(item)) = self.items.get(self.slot) else { return false };
        let (mode, list) = if self.steal {
            (v.steal_filter.get(), &v.steal_items)
        } else {
            (v.dump_filter.get(), &v.dump_items)
        };
        let id = inv::id_of(host, *item);
        let listed = list.with(|l| id.is_some_and(|id| l.contains(&id)));
        match mode {
            ListMode::Whitelist => listed,
            ListMode::Blacklist => !listed,
            ListMode::None => true,
        }
    }

    /// Goes on until the next sleep; false when it is over.
    fn go(&mut self, host: &mut dyn ClientHost, v: &Values) -> bool {
        loop {
            if let Some(menu) = inv::menu(host).filter(|m| *m == self.container) {
                let count = menu.slot_count(host).unwrap_or(0);
                self.items = (0..count).map(|i| Some(menu.slot(host, i)??.item())).collect();
            }
            match self.due {
                None => {
                    while self.slot < self.end && !self.wanted(host, v) {
                        self.slot += 1;
                    }
                    if self.slot >= self.end || host.current_screen().is_none() {
                        return false;
                    }
                    let sleep = if std::mem::take(&mut self.initial) {
                        v.auto_steal_init_delay.get()
                    } else {
                        v.sleep_time()
                    };
                    self.due = Some(self.clock + Duration::from_millis(sleep.max(0) as u64));
                }
                Some(due) => {
                    if Instant::now() < due {
                        return true;
                    }
                    self.clock = due;
                    self.due = None;
                    if host.current_screen().is_none() {
                        return false;
                    }
                    if self.steal && v.steal_drop.get() {
                        // without drop-backwards Meteor does nothing here
                        if v.drop_backwards.get() {
                            BACKWARDS.with_borrow_mut(|l| l.push(self.slot));
                        }
                    } else {
                        inv::shift_click_id(host, self.slot);
                    }
                    self.slot += 1;
                }
            }
        }
    }
}

/// After every frame.
pub fn frame(host: &mut dyn ClientHost) {
    let asked = ASKED.take();
    if asked.is_empty() && MOVES.with_borrow(Vec::is_empty) {
        return;
    }
    let Some(v) = VALUES.with_borrow(Clone::clone) else { return };
    let in_world = host.local_player().is_some();
    for a in asked {
        match a {
            Ask::CheckAutoSteal => {
                if v.auto_steal.get() && v.auto_dump.get() {
                    if let Some(m) = modules::get("inventory-tweaks")
                        && in_world
                    {
                        m.error(host, "You can't enable Auto Steal and Auto Dump at the same time!");
                    }
                    v.auto_dump.set(false);
                }
            }
            _ if !in_world => {}
            Ask::Close => {
                send_close(host);
                INV_OPENED.set(false);
            }
            Ask::Move { steal } => start_moving(host, steal),
            Ask::Opened => {
                let Some(menu) = inv::menu(host) else { continue };
                if can_steal(&v, menu.kind(host).flatten().as_deref()) {
                    if v.auto_steal.get() {
                        start_moving(host, true);
                    } else if v.auto_dump.get() {
                        start_moving(host, false);
                    }
                }
            }
            Ask::Sort(carried, hovered) => {
                if carried {
                    let empty = inv::find(host, &|s| s.is_none());
                    let slot = if empty.found() { inv::slot_id(host, empty.slot) } else { None };
                    // Java clicks slot -1 where the free one is not in the menu: nothing happens
                    if slot.is_some() || !empty.found() {
                        inv::click(host, &[MenuClick::Pickup { slot, button: MouseButton::Left }]);
                    }
                }
                if let Some(slot) = hovered
                    && let Some(m) = modules::get("inventory-tweaks")
                    && let Ok(mut b) = m.behaviour.try_borrow_mut()
                {
                    b.sort(&*host, slot);
                }
            }
        }
    }
    let mut moves = MOVES.take();
    moves.retain_mut(|m| in_world && m.go(host, &v));
    MOVES.with_borrow_mut(|l| l.append(&mut moves));
}

/// `ServerboundContainerClosePacket` for the player's own menu.
fn send_close(host: &mut dyn ClientHost) {
    if let Ok(id) = mod_api::Identifier::parse("minecraft:container_close") {
        let _ = host.send_packet(mod_api::ServerboundPlayPacket::new(id, vec![0]));
    }
}

/// The open screen is an `AbstractContainerScreen`.
fn container_screen(host: &dyn ClientHost) -> bool {
    // a lectern has a menu but its screen is a book
    host.current_screen().is_some_and(|s| match &s.menu {
        Some(menu) => !menu.ends_with("lectern"),
        None => matches!(s.id.rsplit(':').next(), Some("inventory" | "creative")),
    })
}

impl Behaviour for InventoryTweaks {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        INV_OPENED.set(false);
    }

    fn on_deactivate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        self.sorter = None;
        SORTING.set(false);
        if INV_OPENED.get() {
            send_close(host);
        }
    }

    // Sorting and armour swapping
    fn screen_press(&mut self, _: &Module, host: &dyn ClientHost, key: &str) -> bool {
        let v = &self.v;
        if !v.sorting_key.with(|k| k.matches(key, modules::screen_modifiers()))
            || !v.sorting_enabled.get()
            || !container_screen(host)
            || SORTING.get()
            || (interact::is_creative(host) && v.disable_in_creative.get())
        {
            return false;
        }
        let Some(menu) = inv::menu(host) else { return false };
        let hovered = menu.hovered_slot(host);
        ask(Ask::Sort(menu.carried(host).flatten().is_some(), hovered));
        SORTING.set(hovered.is_some());
        hovered.is_some()
    }

    fn sort(&mut self, host: &dyn ClientHost, slot: usize) {
        self.sorter = Sorter::new(host, slot);
        SORTING.set(self.sorter.is_some());
    }

    fn screen_opened(&mut self, _: &Module, _: &mut dyn ClientHost, _: &str) {
        self.sorter = None;
        SORTING.set(false);
    }

    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let closed = !container_screen(host) || inv::menu(host) != self.sorter.as_ref().map(|s| s.container);
        if self.sorter.is_some() && (closed || self.sorter.as_mut().is_some_and(|s| s.tick(host, self.v.sorting_delay.get()))) {
            self.sorter = None;
            SORTING.set(false);
        }
        let back = BACKWARDS.take();
        if !back.is_empty()
            && let Some([yaw, pitch]) = host.local_rotation()
        {
            interact::rotate(host, f64::from(yaw) - 180.0, f64::from(pitch));
            for slot in back {
                inv::click(host, &[MenuClick::Throw { slot, whole_stack: true }]);
            }
        }
    }

    // Auto Drop
    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let v = &self.v;
        if container_screen(host) || v.auto_drop_items.with(Vec::is_empty) {
            return;
        }
        for i in if v.auto_drop_exclude_hotbar.get() { 9 } else { 0 }..41 {
            let Some(stack) = inv::stack(host, i) else { continue };
            let listed = inv::id_of(host, stack.item()).is_some_and(|id| v.auto_drop_items.with(|l| l.contains(&id)));
            let armor = (36..=39).contains(&i);
            if listed
                && (!v.auto_drop_only_full_stacks.get() || stack.count() == max_stack(host, &stack))
                && !(v.auto_drop_exclude_equipped.get() && armor)
            {
                // Meteor counts the armor slots from the head, the inventory from the feet
                let slot = if armor { Some(5 + (i as usize - 36)) } else { inv::slot_id(host, i) };
                if let Some(slot) = slot {
                    inv::click(host, &[MenuClick::Throw { slot, whole_stack: true }]);
                }
            }
        }
    }

    // XCarry
    fn packet_send(&mut self, _: &Module, host: &dyn ClientHost, event: &mut mod_api::ClientPacketSendEvent<'_>) -> Flow {
        if self.v.x_carry.get()
            && event.packet.id.to_string() == "minecraft:container_close"
            && inv::is_inventory_menu(host)
        {
            INV_OPENED.set(true);
            return Flow::Cancel;
        }
        Flow::Continue
    }
}

fn max_stack(host: &dyn ClientHost, stack: &ItemStack) -> u32 {
    inv::menu(host).and_then(|m| m.stack_limit(host, stack)).unwrap_or(64)
}

// InventorySorter

#[derive(Clone, Copy, PartialEq)]
enum InvPart {
    Hotbar,
    Player,
    Main,
    Invalid,
}

#[derive(Clone)]
struct Item {
    stack: ItemStack,
    id: String,
    count: u32,
    damage: u32,
    max: u32,
}

impl Item {
    /// `new ItemStack(item, count)`
    fn fresh(&self, count: u32) -> Self {
        Item { count, damage: 0, ..self.clone() }
    }
}

struct MySlot {
    id: usize,
    item: Option<Item>,
}

struct Sorter {
    /// The client's menus tell no container id; the handle holds it.
    container: MenuRef,
    actions: Vec<(usize, usize)>,
    timer: i32,
    current: usize,
}

impl Sorter {
    /// None when the slot is not in a part that can be sorted.
    fn new(host: &dyn ClientHost, origin: usize) -> Option<Self> {
        let menu = inv::menu(host)?;
        let kind = menu.kind(host).flatten();
        let chest = kind.is_some_and(|k| k.starts_with("minecraft:generic_9x") || k == "minecraft:shulker_box");
        let kinds = menu.slot_kinds(host)?;
        let part = |slot: usize| match kinds.get(slot) {
            Some(MenuSlotKind::Player(0..=8)) => InvPart::Hotbar,
            Some(MenuSlotKind::Player(9..=35)) => InvPart::Player,
            Some(MenuSlotKind::Player(_)) | None => InvPart::Invalid,
            Some(_) if chest => InvPart::Main,
            Some(_) => InvPart::Invalid,
        };
        let origin = part(origin);
        if origin == InvPart::Invalid || origin == InvPart::Hotbar {
            return None;
        }
        let item = |slot| {
            let stack = menu.slot(host, slot)??;
            Some(Item {
                id: inv::id_of(host, stack.item()).unwrap_or_default(),
                count: stack.count(),
                damage: stack.damage(),
                max: max_stack(host, &stack),
                stack,
            })
        };
        let mut slots: Vec<MySlot> =
            (0..kinds.len()).filter(|i| part(*i) == origin).map(|id| MySlot { id, item: item(id) }).collect();
        let mut actions = Vec::new();
        stacking(&mut slots, &mut actions);
        sorting(&mut slots, &mut actions);
        Some(Sorter { container: menu, actions, timer: 0, current: 0 })
    }

    fn tick(&mut self, host: &mut dyn ClientHost, delay: i32) -> bool {
        let Some(&(from, to)) = self.actions.get(self.current) else { return true };
        if self.timer >= delay {
            self.timer = 0;
        } else {
            self.timer += 1;
            return false;
        }
        inv::move_ids(host, from, to);
        self.current += 1;
        false
    }
}

/// `generateStackingActions`
fn stacking(slots: &mut [MySlot], actions: &mut Vec<(usize, usize)>) {
    // the slots that can be stacked, by what is in them
    let mut map: Vec<(ItemStack, Vec<usize>)> = Vec::new();
    for (i, slot) in slots.iter().enumerate() {
        let Some(item) = &slot.item else { continue };
        if item.max <= 1 || item.damage > 0 || item.count >= item.max {
            continue;
        }
        match map.iter_mut().find(|(s, _)| s.same_item(&item.stack) && s.same_components(&item.stack)) {
            Some((_, l)) => l.push(i),
            None => map.push((item.stack.clone(), vec![i])),
        }
    }
    for (_, list) in map {
        let mut target: Option<usize> = None;
        let mut i = 0;
        while i < list.len() {
            let slot = list[i];
            let Some(to) = target else {
                target = Some(slot);
                i += 1;
                continue;
            };
            actions.push((slots[slot].id, slots[to].id));
            let (Some(a), Some(b)) = (slots[to].item.clone(), slots[slot].item.clone()) else { break };
            if a.count + b.count <= a.max {
                // the two combine without any leftovers
                let count = a.count + b.count;
                slots[to].item = Some(a.fresh(count));
                slots[slot].item = None;
                if count >= a.max {
                    target = None;
                }
                i += 1;
            } else {
                // what is left over is the next stack to fill
                let needed = a.max - a.count;
                slots[to].item = Some(a.fresh(a.max));
                slots[slot].item = Some(b.fresh(b.count - needed));
                target = None;
            }
        }
    }
}

/// `generateSortingActions`
fn sorting(slots: &mut [MySlot], actions: &mut Vec<(usize, usize)>) {
    for i in 0..slots.len() {
        let mut best = i;
        for j in i + 1..slots.len() {
            if better(slots[best].item.as_ref(), slots[j].item.as_ref()) {
                best = j;
            }
        }
        if slots[best].item.is_some() && best != i {
            actions.push((slots[best].id, slots[i].id));
            let item = slots[best].item.take();
            slots[best].item = std::mem::replace(&mut slots[i].item, item);
        }
    }
}

/// `isSlotBetter`
fn better(best: Option<&Item>, slot: Option<&Item>) -> bool {
    let (best, slot) = match (best, slot) {
        (None, Some(_)) => return true,
        (Some(best), Some(slot)) => (best, slot),
        (_, None) => return false,
    };
    // `Identifier.compareTo`: the path, then the namespace
    let key = |i: &Item| {
        let (namespace, path) = i.id.split_once(':').unwrap_or(("", &i.id));
        (path.to_owned(), namespace.to_owned())
    };
    match key(best).cmp(&key(slot)) {
        std::cmp::Ordering::Equal if slot.count != best.count => slot.count > best.count,
        std::cmp::Ordering::Equal => slot.damage > best.damage,
        order => order.is_gt(),
    }
}
