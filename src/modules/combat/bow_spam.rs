//! `systems.modules.combat.BowSpam`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, int};
use crate::{game, inv};
use mod_api::{ClientHost, ItemStack};

struct BowSpam {
    charge: Setting<i32>,
    only_when_holding: Setting<bool>,
    spam_crossbows: Setting<bool>,
    crossbow_delay: Setting<i32>,
    search_inventory: Setting<bool>,
    was_bow: bool,
    was_holding: bool,
    ticks: i32,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "bow-spam", "Spams bows and crossbows.")
            .aliases(&["auto-bow", "crossbow-spam", "auto-crossbow"]),
        |settings: &Settings| {
            let g = settings.default_group();
            let c = settings.group("Crossbows");
            BowSpam {
                charge: g.add(
                    int("charge", "How long to charge the bow before releasing in ticks.", 5).range(4, 20).slider(4, 20),
                ),
                only_when_holding: g.add(boolean(
                    "when-holding-right-click",
                    "Works only when holding right click.",
                    false,
                )),
                spam_crossbows: c.add(boolean(
                    "spam-crossbows",
                    "Whether to spam loaded crossbows; takes priority over charging bows.",
                    true,
                )),
                crossbow_delay: c.add(
                    int("crossbow-delay", "Delay between shooting crossbows in ticks.", 10).slider(0, 20).min(0),
                ),
                search_inventory: c.add(boolean(
                    "search-inventory",
                    "Whether to search your inventory to find loaded crossbows.",
                    true,
                )),
                was_bow: false,
                was_holding: false,
                ticks: 0,
            }
        },
    );
}

/// `stack.getItem() instanceof CrossbowItem && CrossbowItem.isCharged(stack)`.
fn loaded_crossbow(host: &dyn ClientHost, stack: Option<&ItemStack>) -> bool {
    inv::is(host, stack, "minecraft:crossbow")
        && stack
            .and_then(|s| inv::component(host, s, "minecraft:charged_projectiles"))
            .is_some_and(|t| format!("{t:?}").contains("minecraft:"))
}

impl Behaviour for BowSpam {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.was_bow = false;
        self.was_holding = false;
    }

    fn on_deactivate(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        game::set_use_key(host, false);
    }

    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        let good = |s: Option<&ItemStack>| loaded_crossbow(host, s);
        let crossbow =
            if self.search_inventory.get() { inv::find(host, &good) } else { inv::find_range(host, &good, 0, 8) };
        if self.spam_crossbows.get() && crossbow.found() {
            if self.ticks < self.crossbow_delay.get() {
                self.ticks += 1;
                return;
            }
            let mut slot = crossbow.slot;
            if !crossbow.is_hotbar() {
                let room = |s: Option<&ItemStack>| {
                    s.is_none_or(|s| s.count() == 0)
                        || inv::is(host, s, "minecraft:crossbow")
                        || inv::is(host, s, "minecraft:arrow")
                };
                let valid = inv::find_range(host, &room, 0, 8);
                if !valid.found() {
                    return;
                }
                if let Some(id) = inv::slot_id(host, crossbow.slot) {
                    inv::quick_swap(host, valid.slot as u8, id);
                }
                slot = valid.slot;
            }
            inv::swap(host, slot, true);
            game::use_item(false);
            inv::swap_back(host);
            self.ticks = 0;
            return;
        }
        if !super::has_arrows(host) {
            return;
        }
        if !self.only_when_holding.get() || game::use_key() {
            let bow = "minecraft:bow";
            let is_bow = inv::is(host, inv::main_hand(host).as_ref(), bow) || inv::is(host, inv::off_hand(host).as_ref(), bow);
            if !is_bow && self.was_bow {
                game::set_use_key(host, false);
            }
            self.was_bow = is_bow;
            if !is_bow {
                return;
            }
            if game::use_ticks() >= self.charge.get() {
                game::release_item();
            } else {
                game::set_use_key(host, true);
            }
            self.was_holding = game::use_key();
        } else if self.was_holding {
            game::set_use_key(host, false);
            self.was_holding = false;
        }
    }
}
