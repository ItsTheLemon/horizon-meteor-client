//! `systems.modules.player.AutoMend`.
use crate::inv;
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, list};
use mod_api::{ClientHost, ItemStack};

struct AutoMend {
    blacklist: Setting<Vec<String>>,
    force: Setting<bool>,
    auto_disable: Setting<bool>,

    did_move: bool,
}

pub fn register() {
    crate::modules::add(
        Info::new(
            Category::Player,
            "auto-mend",
            "Automatically replaces items in your offhand with mending when fully repaired.",
        ),
        |settings: &Settings| {
            let g = settings.default_group();
            AutoMend {
                blacklist: g.add(list(ListOf::Item, "blacklist", "Item blacklist.", &[])),
                force: g.add(boolean(
                    "force",
                    "Replaces item in offhand even if there is some other non-repairable item.",
                    false,
                )),
                auto_disable: g.add(boolean(
                    "auto-disable",
                    "Automatically disables when there are no more items to repair.",
                    true,
                )),
                did_move: false,
            }
        },
    );
}

fn mending(stack: &ItemStack) -> bool {
    inv::has_enchantment(stack, "minecraft:mending")
}

impl AutoMend {
    fn should_wait(&self, host: &dyn ClientHost) -> bool {
        let Some(stack) = inv::off_hand(host) else { return false };
        if mending(&stack) {
            return stack.damage() != 0;
        }
        !self.force.get()
    }

    fn slot(&self, host: &dyn ClientHost) -> i32 {
        let good = |stack: Option<&ItemStack>| {
            stack.is_some_and(|s| {
                inv::id_of(host, s.item()).is_none_or(|id| self.blacklist.with(|l| !l.contains(&id)))
                    && mending(s)
                    && s.damage() > 0
            })
        };
        inv::find_range(host, &good, 0, 35).slot
    }
}

impl Behaviour for AutoMend {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.did_move = false;
    }

    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if self.should_wait(&*host) {
            return;
        }
        let slot = self.slot(&*host);
        if slot == -1 {
            if self.auto_disable.get() {
                m.info(host, "Repaired all items, disabling");
                if self.did_move {
                    let empty = inv::find_range(&*host, &|s| s.is_none(), 0, 35).slot;
                    inv::move_(host, inv::OFFHAND, empty);
                }
                m.queue_toggle();
            }
        } else {
            inv::move_(host, slot, inv::OFFHAND);
            self.did_move = true;
        }
    }
}
