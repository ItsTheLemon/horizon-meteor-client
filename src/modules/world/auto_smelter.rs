//! `systems.modules.world.AutoSmelter`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, int, list};
use crate::{interact, inv};
use mod_api::{ClientHost, ItemStack, MenuClick, MenuRef, MouseButton};

struct AutoSmelter {
    fuel_items: Setting<Vec<String>>,
    per_refill: Setting<i32>,
    smeltable: Setting<Vec<String>>,
    disable_when_out: Setting<bool>,
    auto_close: Setting<bool>,
    ticks: u32,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::World, "auto-smelter", "Automatically smelts items from your inventory"),
        AutoSmelter::new,
    );
}

fn slot(host: &dyn ClientHost, menu: MenuRef, index: usize) -> Option<ItemStack> {
    menu.slot(host, index).flatten()
}

/// The list's id of this stack's item, when it is on the list.
fn listed(host: &dyn ClientHost, list: &Setting<Vec<String>>, stack: &ItemStack) -> Option<String> {
    list.with(|l| l.iter().find(|id| inv::key(host, id) == Some(stack.item())).cloned())
}

impl AutoSmelter {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        AutoSmelter {
            fuel_items: g.add(list(ListOf::Item, "fuel-items", "Items to use as fuel", &["minecraft:coal", "minecraft:charcoal"]).filter(crate::filters::fuel)),
            per_refill: g.add(
                int("fuel-items-per-refill", "How many fuel items to put into the furnace each time it refills", 64)
                    .range(1, 64)
                    .slider(1, 16),
            ),
            smeltable: g.add(list(
                ListOf::Item,
                "smeltable-items",
                "Items to smelt",
                &[
                    "minecraft:iron_ore", "minecraft:gold_ore", "minecraft:copper_ore", "minecraft:raw_iron",
                    "minecraft:raw_copper", "minecraft:raw_gold",
                ],
            ).filter(crate::filters::smeltable)),
            disable_when_out: g.add(boolean("disable-when-out-of-items", "Disable the module when you run out of items", true)),
            auto_close: g.add(boolean("auto-close", "", false)),
            ticks: 0,
        }
    }

    fn check_fuel(&self, m: &Module, host: &mut dyn ClientHost, menu: MenuRef, lit: i32) -> bool {
        if lit > 0 || slot(host, menu, 1).is_some() {
            return true;
        }
        let Some(count) = menu.slot_count(host) else { return true };
        let from = (3..count).find(|&i| {
            slot(host, menu, i).is_some_and(|s| {
                listed(host, &self.fuel_items, &s).is_some()
                    && host.item_default_component(s.item(), "minecraft:cooking_fuel").is_some()
            })
        });
        let Some(from) = from else {
            if self.disable_when_out.get() {
                m.error(host, "You do not have any fuel in your inventory. Disabling.");
                m.queue_toggle();
            }
            return !self.disable_when_out.get();
        };
        let Some(source) = slot(host, menu, from) else { return true };
        let limit = menu.stack_limit(host, &source).unwrap_or(64);
        let amount = (self.per_refill.get().max(0) as u32).min(source.count().min(limit));
        let carried = |host: &dyn ClientHost| menu.carried(host).flatten().is_some();
        if amount == 0 || carried(host) {
            return true;
        }
        inv::click(host, &[MenuClick::Pickup { slot: Some(from), button: MouseButton::Left }]);
        for _ in 0..amount {
            if !carried(host) {
                break;
            }
            inv::click(host, &[MenuClick::Pickup { slot: Some(1), button: MouseButton::Right }]);
        }
        if carried(host) {
            inv::click(host, &[MenuClick::Pickup { slot: Some(from), button: MouseButton::Left }]);
        }
        true
    }

    fn take_results(&self, m: &Module, host: &mut dyn ClientHost, menu: MenuRef) {
        if slot(host, menu, 2).is_none() {
            return;
        }
        inv::shift_click_id(host, 2);
        if slot(host, menu, 2).is_some() {
            m.error(host, "Your inventory is full. Disabling.");
            m.queue_toggle();
        }
    }

    fn insert_items(&self, m: &Module, host: &mut dyn ClientHost, menu: MenuRef, set: &str) {
        if slot(host, menu, 0).is_some() {
            return;
        }
        let Some(count) = menu.slot_count(host) else { return };
        let from = (3..count).find(|&i| {
            slot(host, menu, i).and_then(|s| listed(host, &self.smeltable, &s)).is_some_and(|id| {
                interact::in_recipe_set(set, &id) && interact::in_recipe_set("minecraft:furnace_input", &id)
            })
        });
        match from {
            Some(from) => inv::move_ids(host, from, 0),
            None if self.disable_when_out.get() => {
                m.error(host, "You do not have any items in your inventory that can be smelted. Disabling.");
                m.queue_toggle();
            }
            None => {}
        }
    }
}

impl Behaviour for AutoSmelter {
    /// `AbstractFurnaceScreen`'s `containerTick`.
    fn tick_post(&mut self, m: &Module, host: &mut dyn ClientHost) {
        self.ticks = self.ticks.wrapping_add(1);
        let Some(menu) = inv::menu(host) else { return };
        let set = match menu.kind(host).flatten().as_deref() {
            Some("minecraft:furnace") => "minecraft:furnace_input",
            Some("minecraft:blast_furnace") => "minecraft:blast_furnace_input",
            Some("minecraft:smoker") => "minecraft:smoker_input",
            _ => return,
        };
        if self.ticks % 10 == 0 {
            return;
        }
        let Some([lit, ..]) = interact::menu_data() else { return };
        self.check_fuel(m, host, menu, lit);
        self.take_results(m, host, menu);
        self.insert_items(m, host, menu, set);
        if self.auto_close.get() {
            menu.close(host);
        }
    }
}
