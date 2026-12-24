//! `systems.modules.player.AutoGap`.
use super::auras;
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, int};
use crate::{inv, mobs, pathing, player_ops, utils};
use mod_api::{ClientHost, ItemStack};
use std::cell::Cell;

const GAP: &str = "minecraft:golden_apple";
const EGAP: &str = "minecraft:enchanted_golden_apple";

thread_local! {
    static EATING: Cell<bool> = const { Cell::new(false) };
}

/// `AutoGap.isEating()`.
pub fn is_eating() -> bool {
    EATING.get() && crate::modules::is_active("auto-gap")
}

struct AutoGap {
    allow_egap: Setting<bool>,
    always: Setting<bool>,
    pause_auras: Setting<bool>,
    pause_baritone: Setting<bool>,
    before_expiry: Setting<bool>,
    expiry_threshold: Setting<i32>,
    regeneration: Setting<bool>,
    fire_resistance: Setting<bool>,
    absorption: Setting<bool>,
    health_enabled: Setting<bool>,
    health_threshold: Setting<i32>,

    requires_egap: bool,
    slot: i32,
    prev_slot: i32,
    was_aura: Vec<&'static str>,
    was_baritone: bool,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Player, "auto-gap", "Automatically eats Gaps or E-Gaps."), AutoGap::new);
}

impl AutoGap {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let p = settings.group("Potions");
        let h = settings.group("Health");
        let allow_egap = g.add(boolean("allow-egap", "Allow eating E-Gaps over Gaps if found.", true));
        let before_expiry =
            p.add(boolean("before-expiry", "If it should eat before potion effects expire.", false));
        let (before, egap, egap2) = (before_expiry.clone(), allow_egap.clone(), allow_egap.clone());
        AutoGap {
            always: g.add(boolean("always", "If it should always eat.", false)),
            pause_auras: g.add(boolean("pause-auras", "Pauses all auras when eating.", true)),
            pause_baritone: g.add(boolean("pause-baritone", "Pause baritone when eating.", true)),
            expiry_threshold: p.add(
                int("expiry-threshold", "Time in ticks before the potion effect expires to start eating.", 60)
                    .min(0)
                    .slider_max(200)
                    .visible(move || before.get()),
            ),
            regeneration: p.add(boolean("potions-regeneration", "If it should eat when Regeneration runs out.", false)),
            fire_resistance: p.add(
                boolean(
                    "potions-fire-resistance",
                    "If it should eat when Fire Resistance runs out. Requires E-Gaps.",
                    true,
                )
                .visible(move || egap.get()),
            ),
            absorption: p.add(
                boolean("potions-absorption", "If it should eat when Absorption runs out. Requires E-Gaps.", false)
                    .visible(move || egap2.get()),
            ),
            health_enabled: h.add(boolean("health-enabled", "If it should eat when health drops below threshold.", true)),
            health_threshold: h.add(
                int("health-threshold", "Health threshold to eat at. Includes absorption.", 20).min(0).slider_max(40),
            ),
            allow_egap,
            before_expiry,
            requires_egap: false,
            slot: 0,
            prev_slot: 0,
            was_aura: Vec::new(),
            was_baritone: false,
        }
    }

    fn start_eating(&mut self, host: &mut dyn ClientHost) {
        self.prev_slot = inv::selected(host);
        self.eat(host);
        self.was_aura.clear();
        if self.pause_auras.get() {
            self.was_aura = auras::pause(host);
        }
        self.was_baritone = false;
        if self.pause_baritone.get() && pathing::is_pathing(host) {
            self.was_baritone = true;
            pathing::pause();
        }
    }

    fn eat(&mut self, host: &mut dyn ClientHost) {
        self.change_slot(host, self.slot);
        let _ = host.set_mapping_down("key.use", true);
        if host.local_item_use().is_none() {
            player_ops::right_click();
        }
        EATING.set(true);
    }

    fn stop_eating(&mut self, host: &mut dyn ClientHost) {
        self.change_slot(host, self.prev_slot);
        let _ = host.set_mapping_down("key.use", false);
        EATING.set(false);
        if self.pause_auras.get() {
            auras::resume(host, &self.was_aura);
        }
        if self.pause_baritone.get() && self.was_baritone {
            pathing::resume();
        }
    }

    fn change_slot(&mut self, host: &dyn ClientHost, slot: i32) {
        inv::swap(host, slot, false);
        self.slot = slot;
    }

    fn should_eat(&mut self, host: &dyn ClientHost) -> bool {
        self.requires_egap = false;
        self.always.get() || self.should_eat_potions() || self.should_eat_health(host)
    }

    /// Gone, or about to be.
    fn runs_out(&self, effect: &str) -> bool {
        player_ops::effect(effect)
            .is_none_or(|(duration, ..)| self.before_expiry.get() && duration <= self.expiry_threshold.get())
    }

    fn should_eat_potions(&mut self) -> bool {
        if self.regeneration.get() && self.runs_out("minecraft:regeneration") {
            return true;
        }
        if (self.fire_resistance.get() && self.runs_out("minecraft:fire_resistance"))
            || (self.absorption.get() && self.runs_out("minecraft:absorption"))
        {
            self.requires_egap = true;
            return true;
        }
        false
    }

    fn should_eat_health(&self, host: &dyn ClientHost) -> bool {
        if !self.health_enabled.get() {
            return false;
        }
        let Some(me) = utils::player_entity(host) else { return false };
        let health = mobs::health(host, me).unwrap_or(20.0) + mobs::absorption(host, me);
        // `Math.round`
        ((health + 0.5).floor() as i32) < self.health_threshold.get()
    }

    fn find_slot(&self, host: &dyn ClientHost) -> i32 {
        for i in 0..9 {
            let stack = inv::stack(host, i);
            if inv::is(host, stack.as_ref(), EGAP) && self.allow_egap.get() {
                return i;
            }
            if inv::is(host, stack.as_ref(), GAP) && !self.requires_egap {
                return i;
            }
        }
        -1
    }
}

fn is_not_gap_or_egap(host: &dyn ClientHost, stack: Option<&ItemStack>) -> bool {
    !inv::is(host, stack, GAP) && !inv::is(host, stack, EGAP)
}

impl Behaviour for AutoGap {
    fn on_deactivate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if EATING.get() {
            self.stop_eating(host);
        }
    }

    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if EATING.get() {
            if !self.should_eat(host) {
                self.stop_eating(host);
                return;
            }
            if is_not_gap_or_egap(host, inv::stack(host, self.slot).as_ref()) {
                let slot = self.find_slot(host);
                if slot == -1 {
                    self.stop_eating(host);
                    return;
                }
                self.change_slot(host, slot);
            }
            self.eat(host);
        } else if self.should_eat(host) {
            self.slot = self.find_slot(host);
            if self.slot != -1 {
                self.start_eating(host);
            }
        }
    }

    fn item_use_no_target(&self, _: &Module) -> bool {
        EATING.get()
    }
}
