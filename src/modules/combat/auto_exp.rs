//! `systems.modules.combat.AutoEXP`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, int};
use crate::{game, inv, player, rotations};
use mod_api::{ClientHost, Hand, ItemStack};

crate::meteor_enum! {
    pub enum Mode { Armor => "Armor", Hands => "Hands", Both => "Both" }
}

struct AutoExp {
    mode: Setting<Mode>,
    replenish: Setting<bool>,
    only_ground: Setting<bool>,
    slot: Setting<i32>,
    min_threshold: Setting<i32>,
    max_threshold: Setting<i32>,
    repairing: i32,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "auto-exp", "Automatically repairs your armor and tools in pvp."),
        AutoExp::new,
    );
}

fn needs_repair(host: &dyn ClientHost, stack: Option<&ItemStack>, threshold: i32) -> bool {
    let Some(stack) = stack else { return false };
    if inv::enchantment_level(Some(stack), "minecraft:mending") == 0 {
        return false;
    }
    let max = f64::from(inv::max_damage(host, stack));
    f64::from(inv::durability_left(host, stack).unwrap_or(0)) / max * 100.0 <= f64::from(threshold)
}

impl AutoExp {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let mode = g.add(Mode::setting("mode", "Which items to repair.", Mode::Both));
        let replenish =
            g.add(boolean("replenish", "Automatically replenishes exp into a selected hotbar slot.", true));
        let shown = replenish.clone();
        AutoExp {
            mode,
            replenish,
            only_ground: g.add(boolean("only-on-ground", "Only throw when the player is on the ground.", false)),
            slot: g.add(
                int("exp-slot", "The slot to replenish exp into.", 6)
                    .range(1, 9)
                    .slider(1, 9)
                    .visible(move || shown.get()),
            ),
            min_threshold: g.add(
                int(
                    "min-threshold",
                    "The minimum durability percentage that an item needs to fall to, to be repaired.",
                    30,
                )
                .range(1, 100)
                .slider(1, 100),
            ),
            max_threshold: g.add(
                int("max-threshold", "The maximum durability percentage to repair items to.", 80)
                    .range(1, 100)
                    .slider(1, 100),
            ),
            repairing: -1,
        }
    }
}

impl Behaviour for AutoExp {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.repairing = -1;
    }

    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if self.only_ground.get() && !player::on_ground(host) {
            return;
        }
        if self.repairing == -1 {
            let min = self.min_threshold.get();
            let worn = |i: &i32| needs_repair(host, inv::stack(host, *i).as_ref(), min);
            if self.mode.get() != Mode::Hands {
                self.repairing = (36..40).find(worn).unwrap_or(-1);
            }
            if self.mode.get() != Mode::Armor && self.repairing == -1 {
                self.repairing = [inv::selected(host), inv::OFFHAND].into_iter().find(worn).unwrap_or(-1);
            }
        }
        if self.repairing == -1 {
            return;
        }
        if !needs_repair(host, inv::stack(host, self.repairing).as_ref(), self.max_threshold.get()) {
            self.repairing = -1;
            return;
        }
        let exp = inv::find_item(host, &["minecraft:experience_bottle"]);
        if !exp.found() {
            return;
        }
        if !exp.is_hotbar() && !exp.is_offhand() {
            if !self.replenish.get() {
                return;
            }
            inv::move_(host, exp.slot, self.slot.get() - 1);
        }
        let yaw = f64::from(game::look()[0]);
        rotations::rotate_then(yaw, 90.0, 0, move |host| match exp.hand(host) {
            Some(hand) => {
                game::use_item(hand == Hand::Off);
            }
            None => {
                inv::swap(host, exp.slot, true);
                game::use_item(false);
                inv::swap_back(host);
            }
        });
    }
}
