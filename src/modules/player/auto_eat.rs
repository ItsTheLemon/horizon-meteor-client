//! `systems.modules.player.AutoEat`.
use super::auras;
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, double, int, list};
use crate::{inv, mobs, pathing, player_ops, utils};
use mod_api::{ClientHost, ItemStack};
use std::cell::Cell;

crate::meteor_enum!(
    enum ThresholdMode { Health => "Health", Hunger => "Hunger", Any => "Any", Both => "Both" }
);
crate::meteor_enum!(
    enum Priority { Combined => "Combined", Hunger => "Hunger", Saturation => "Saturation" }
);

thread_local! {
    static EATING: Cell<bool> = const { Cell::new(false) };
}

/// `AutoEat.eating`.
pub fn is_eating() -> bool {
    EATING.get()
}

struct AutoEat {
    blacklist: Setting<Vec<String>>,
    pause_auras: Setting<bool>,
    pause_baritone: Setting<bool>,
    search_inventory: Setting<bool>,
    prioritise: Setting<Priority>,
    threshold_mode: Setting<ThresholdMode>,
    health_threshold: Setting<f64>,
    hunger_threshold: Setting<i32>,

    slot: i32,
    prev_slot: i32,
    was_aura: Vec<&'static str>,
    was_baritone: bool,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Player, "auto-eat", "Automatically eats food."), AutoEat::new);
}

impl AutoEat {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let t = settings.group("Threshold");
        let blacklist = g.add(list(
            ListOf::Item,
            "blacklist",
            "Which items to not eat.",
            &[
                "minecraft:enchanted_golden_apple",
                "minecraft:golden_apple",
                "minecraft:chorus_fruit",
                "minecraft:poisonous_potato",
                "minecraft:pufferfish",
                "minecraft:chicken",
                "minecraft:rotten_flesh",
                "minecraft:spider_eye",
                "minecraft:suspicious_stew",
            ],
        ));
        let pause_auras = g.add(boolean("pause-auras", "Pauses all auras when eating.", true));
        let pause_baritone = g.add(boolean("pause-baritone", "Pause baritone when eating.", true));
        let search_inventory =
            g.add(boolean("search-inventory", "Search the full inventory for food, not only the hotbar.", false));
        let prioritise = g.add(Priority::setting(
            "food-priority",
            "Which aspect of the food to prioritise selecting for.",
            Priority::Saturation,
        ));
        let threshold_mode = t.add(ThresholdMode::setting(
            "threshold-mode",
            "The threshold mode to trigger auto eat.\n'Both' == health AND hunger, 'Any' == health OR hunger",
            ThresholdMode::Any,
        ));
        let mode = threshold_mode.clone();
        let health_threshold = t.add(
            double("health-threshold", "The level of health you eat at.", 10.0)
                .range(1, 19)
                .slider(1, 19)
                .visible(move || mode.get() != ThresholdMode::Hunger),
        );
        let mode = threshold_mode.clone();
        let hunger_threshold = t.add(
            int("hunger-threshold", "The level of hunger you eat at.", 16)
                .range(1, 19)
                .slider(1, 19)
                .visible(move || mode.get() != ThresholdMode::Health),
        );
        AutoEat {
            blacklist,
            pause_auras,
            pause_baritone,
            search_inventory,
            prioritise,
            threshold_mode,
            health_threshold,
            hunger_threshold,
            slot: 0,
            prev_slot: 0,
            was_aura: Vec::new(),
            was_baritone: false,
        }
    }

    fn start_eating(&mut self, host: &mut dyn ClientHost) {
        self.prev_slot = inv::selected(host);
        self.eat(host);
        if !is_eating() {
            return;
        }
        self.was_aura.clear();
        if self.pause_auras.get() {
            self.was_aura = auras::pause(host);
        }
        if self.pause_baritone.get() && pathing::is_pathing(host) && !self.was_baritone {
            self.was_baritone = true;
            pathing::pause();
        }
    }

    fn eat(&mut self, host: &mut dyn ClientHost) {
        if !self.change_slot(host, self.slot) {
            return;
        }
        let _ = host.set_mapping_down("key.use", true);
        if host.local_item_use().is_none() {
            player_ops::right_click();
        }
        EATING.set(true);
    }

    fn stop_eating(&mut self, host: &mut dyn ClientHost) {
        if self.prev_slot != inv::OFFHAND {
            self.change_slot(host, self.prev_slot);
        }
        let _ = host.set_mapping_down("key.use", false);
        EATING.set(false);
        if self.pause_auras.get() {
            auras::resume(host, &self.was_aura);
        }
        if self.pause_baritone.get() && self.was_baritone {
            self.was_baritone = false;
            pathing::resume();
        }
    }

    fn change_slot(&mut self, host: &mut dyn ClientHost, slot: i32) -> bool {
        if slot == inv::OFFHAND {
            self.slot = inv::OFFHAND;
            return true;
        }
        if (inv::HOTBAR_START..=inv::HOTBAR_END).contains(&slot) {
            inv::swap(host, slot, false);
            self.slot = slot;
            return true;
        }
        let empty = inv::find_range(host, &|s| s.is_none(), inv::HOTBAR_START, inv::HOTBAR_END).slot;
        if empty == -1 {
            return false;
        }
        inv::move_(host, slot, empty);
        inv::swap(host, empty, false);
        self.slot = empty;
        true
    }

    fn should_eat(&mut self, host: &dyn ClientHost) -> bool {
        let Some(me) = utils::player_entity(host) else { return false };
        let health_low = f64::from(mobs::health(host, me).unwrap_or(20.0)) <= self.health_threshold.get();
        let hunger_low = player_ops::food_level() <= self.hunger_threshold.get();
        let low = match self.threshold_mode.get() {
            ThresholdMode::Health => health_low,
            ThresholdMode::Hunger => hunger_low,
            ThresholdMode::Any => health_low || hunger_low,
            ThresholdMode::Both => health_low && hunger_low,
        };
        if !low {
            return false;
        }
        self.slot = self.find_slot(host);
        self.slot != -1
    }

    fn find_slot(&self, host: &dyn ClientHost) -> i32 {
        if self.is_edible(host, inv::off_hand(host).as_ref()) {
            return inv::OFFHAND;
        }
        let slot = self.find_best_food(host, inv::HOTBAR_START, inv::HOTBAR_END);
        if slot != -1 {
            return slot;
        }
        if self.search_inventory.get() {
            return self.find_best_food(host, inv::MAIN_START, inv::MAIN_END);
        }
        -1
    }

    fn find_best_food(&self, host: &dyn ClientHost, start: i32, end: i32) -> i32 {
        let mut best = -1;
        let mut best_hunger = -1.0;
        for i in start..=end {
            let Some(stack) = inv::stack(host, i) else { continue };
            if !self.is_edible(host, Some(&stack)) {
                continue;
            }
            let Some(food) = inv::food(host, &stack) else { continue };
            let hunger = match self.prioritise.get() {
                Priority::Combined => food.nutrition as f32 + food.saturation,
                Priority::Hunger => food.nutrition as f32,
                Priority::Saturation => food.saturation,
            };
            if hunger > best_hunger {
                best_hunger = hunger;
                best = i;
            }
        }
        best
    }

    fn is_edible(&self, host: &dyn ClientHost, stack: Option<&ItemStack>) -> bool {
        let Some(stack) = stack else { return false };
        if !inv::is_food(host, stack.item()) {
            return false;
        }
        let id = inv::id_of(host, stack.item()).unwrap_or_default();
        if self.blacklist.with(|l| l.contains(&id)) {
            return false;
        }
        inv::food(host, stack).is_some_and(|f| player_ops::food_level() < 20 || f.can_always_eat)
    }
}

impl Behaviour for AutoEat {
    fn on_deactivate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if is_eating() {
            self.stop_eating(host);
        }
    }

    fn tick_priorities(&self) -> &'static [i32] {
        &[-100]
    }
    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if utils::player_entity(host).is_none() || super::auto_gap::is_eating() {
            return;
        }
        if is_eating() {
            if !self.should_eat(host) {
                self.stop_eating(host);
                return;
            }
            if !self.is_edible(host, inv::stack(host, self.slot).as_ref()) {
                let slot = self.find_slot(host);
                if slot == -1 {
                    self.stop_eating(host);
                    return;
                }
                self.change_slot(host, slot);
            }
            self.eat(host);
            return;
        }
        if self.should_eat(host) {
            self.start_eating(host);
        }
    }

    fn item_use_no_target(&self, _: &Module) -> bool {
        is_eating()
    }
}
