//! `systems.modules.player.AutoReplenish`.
use crate::inv;
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, int, list};
use mod_api::{ClientHost, ItemStack};

struct AutoReplenish {
    min_count: Setting<i32>,
    tick_delay: Setting<i32>,
    offhand: Setting<bool>,
    unstackable: Setting<bool>,
    same_enchants: Setting<bool>,
    search_hotbar: Setting<bool>,
    excluded_items: Setting<Vec<String>>,

    items: [Option<ItemStack>; 10],
    prev_had_open_screen: bool,
    tick_delay_left: i32,
}

pub fn register() {
    crate::modules::add(
        Info::new(
            Category::Player,
            "auto-replenish",
            "Automatically refills items in your hotbar, main hand, or offhand.",
        ),
        AutoReplenish::new,
    );
}

impl AutoReplenish {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let min_count = g.add(
            int("min-count", "Replenish a slot when it reaches this item count.", 8).min(1).slider(1, 63),
        );
        let tick_delay =
            g.add(int("delay", "How long in ticks to wait between replenishing your hotbar.", 1).min(0));
        let offhand = g.add(boolean("offhand", "Whether or not to replenish items in your offhand.", true));
        let unstackable = g.add(boolean("unstackable", "Replenish unstackable items.", true));
        let on = unstackable.clone();
        let same_enchants = g.add(
            boolean("same-enchants", "Only replace unstackables with items that have the same enchants.", true)
                .visible(move || on.get()),
        );
        AutoReplenish {
            min_count,
            tick_delay,
            offhand,
            unstackable,
            same_enchants,
            search_hotbar: g.add(boolean(
                "search-hotbar",
                "Combine stacks in your hotbar/offhand as a last resort.",
                false,
            )),
            excluded_items: g.add(list(ListOf::Item, "excluded-items", "Items that won't be replenished.", &[])),
            items: Default::default(),
            prev_had_open_screen: false,
            tick_delay_left: 0,
        }
    }

    fn excluded(&self, host: &dyn ClientHost, stack: Option<&ItemStack>) -> bool {
        let id = stack.map_or(Some("minecraft:air".into()), |s| inv::id_of(host, s.item()));
        id.is_some_and(|id| self.excluded_items.with(|l| l.contains(&id)))
    }

    fn check_slot(&mut self, host: &mut dyn ClientHost, index: usize, stack: Option<ItemStack>) {
        let prev = std::mem::replace(&mut self.items[index], stack.clone());
        let slot = if index == 9 { inv::OFFHAND } else { index as i32 };
        if self.excluded(host, stack.as_ref()) || self.excluded(host, prev.as_ref()) {
            return;
        }
        let min_count = self.min_count.get();
        let mut from = -1;
        match (&stack, &prev) {
            (Some(stack), _) => {
                let count = stack.count() as i32;
                if inv::is_stackable(host, stack) && count <= min_count {
                    from = self.find_item(host, stack, slot, min_count - count + 1, true);
                }
            }
            (None, Some(prev)) => {
                if inv::is_stackable(host, prev) {
                    from = self.find_item(host, prev, slot, min_count + 1, false);
                } else if self.unstackable.get() {
                    from = self.find_item(host, prev, slot, 1, false);
                }
            }
            (None, None) => {}
        }
        let selected = inv::selected(host);
        if from == selected || from == inv::OFFHAND {
            return;
        }
        if from < 9 && from < slot && slot != selected && slot != inv::OFFHAND {
            return;
        }
        inv::move_(host, from, slot);
    }

    fn find_item(&self, host: &dyn ClientHost, look_for: &ItemStack, excluded: i32, good: i32, combine: bool) -> i32 {
        let mut slot = -1;
        let mut count = 0;
        // `getContainerSize() - 2`, down to the first main or hotbar slot
        for i in ((if self.search_hotbar.get() { 0 } else { 9 })..=41).rev() {
            if i == excluded {
                continue;
            }
            let Some(stack) = inv::stack(host, i) else { continue };
            if stack.item() != look_for.item() || (combine && !look_for.is_stackable_with(&stack)) {
                continue;
            }
            let enchantments = |s| inv::component(host, s, "minecraft:enchantments");
            if self.same_enchants.get() && enchantments(&stack) != enchantments(look_for) {
                continue;
            }
            if stack.count() as i32 > count {
                slot = i;
                count = stack.count() as i32;
                if count >= good {
                    break;
                }
            }
        }
        slot
    }

    fn fill_items(&mut self, host: &dyn ClientHost) {
        for i in 0..9 {
            self.items[i] = inv::stack(host, i as i32);
        }
        self.items[9] = inv::off_hand(host);
    }
}

impl Behaviour for AutoReplenish {
    fn on_activate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        self.fill_items(host);
        self.tick_delay_left = self.tick_delay.get();
        self.prev_had_open_screen = crate::screen_id(host).is_some();
    }

    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let open = crate::screen_id(host).is_some();
        if !open && self.prev_had_open_screen {
            self.fill_items(host);
        }
        self.prev_had_open_screen = open;
        if open || inv::menu(host).and_then(|m| m.slot_count(host)) != Some(46) {
            return;
        }
        if self.tick_delay_left > 0 {
            self.tick_delay_left -= 1;
            return;
        }
        for i in 0..9 {
            let stack = inv::stack(host, i as i32);
            self.check_slot(host, i, stack);
        }
        if self.offhand.get() && !inv::offhand_locked() {
            let stack = inv::off_hand(host);
            self.check_slot(host, 9, stack);
        }
        self.tick_delay_left = self.tick_delay.get();
    }
}
