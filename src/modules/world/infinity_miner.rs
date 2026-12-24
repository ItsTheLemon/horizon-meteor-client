//! `systems.modules.world.InfinityMiner`. Registered only where Baritone is installed, as Java's needs it.
use crate::inv;
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, double, list};
use baritone::api;
use mod_api::{ClientHost, ItemStack, Text};

struct InfinityMiner {
    target_blocks: Setting<Vec<String>>,
    target_items: Setting<Vec<String>>,
    repair_blocks: Setting<Vec<String>>,
    start_repairing: Setting<f64>,
    start_mining: Setting<f64>,
    walk_home: Setting<bool>,
    log_out: Setting<bool>,
    home: [i32; 3],
    prev_mine_scan_dropped_items: bool,
    repairing: bool,
}

pub fn register() {
    crate::modules::add(
        Info::new(
            Category::World,
            "infinity-miner",
            "Allows you to essentially mine forever by mining repair blocks when the durability gets low. Needs a mending pickaxe.",
        ),
        InfinityMiner::new,
    );
}

fn block_position(host: &dyn ClientHost) -> [i32; 3] {
    let p: [f64; 3] = crate::player::position(host).into();
    p.map(|c| c.floor() as i32)
}

fn usable_pickaxe(host: &dyn ClientHost, stack: Option<&ItemStack>) -> bool {
    inv::in_tag(host, stack, "minecraft:pickaxes")
        && stack.is_some_and(|s| inv::has_enchantment(s, "minecraft:mending") && !inv::has_enchantment(s, "minecraft:silk_touch"))
}

fn mine(host: &dyn ClientHost, blocks: &Setting<Vec<String>>) {
    api::stop(host);
    blocks.with(|b| api::mine(host, &b.iter().map(String::as_str).collect::<Vec<_>>()));
}

impl InfinityMiner {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let full = settings.group("When Full");
        InfinityMiner {
            target_blocks: g.add(
                list(
                    ListOf::Block,
                    "target-blocks",
                    "The target blocks to mine.",
                    &["minecraft:diamond_ore", "minecraft:deepslate_diamond_ore"],
                )
                .filter(crate::filters::mineable),
            ),
            target_items: g.add(list(ListOf::Item, "target-items", "The target items to collect.", &["minecraft:diamond"])),
            repair_blocks: g.add(
                list(
                    ListOf::Block,
                    "repair-blocks",
                    "The repair blocks to mine.",
                    &["minecraft:coal_ore", "minecraft:redstone_ore", "minecraft:nether_quartz_ore"],
                )
                .filter(crate::filters::mineable),
            ),
            start_repairing: g.add(
                double("repair-threshold", "The durability percentage at which to start repairing.", 20.0).range(1, 99).slider(1, 99),
            ),
            start_mining: g.add(
                double("mine-threshold", "The durability percentage at which to start mining.", 70.0).range(1, 99).slider(1, 99),
            ),
            walk_home: full.add(boolean("walk-home", "Will walk 'home' when your inventory is full.", false)),
            log_out: full.add(boolean(
                "log-out",
                "Logs out when your inventory is full. Will walk home FIRST if walk home is enabled.",
                false,
            )),
            home: [0; 3],
            prev_mine_scan_dropped_items: false,
            repairing: false,
        }
    }

    fn needs_repair(&self, host: &dyn ClientHost) -> bool {
        let (max, damage) = inv::main_hand(host).map_or((0, 0), |s| (inv::max_damage(host, &s) as i32, s.damage() as i32));
        let percentage = f64::from((max - damage) as f32 * 100.0 / max as f32);
        !(percentage > self.start_mining.get() || (percentage > self.start_repairing.get() && !self.repairing))
    }

    fn find_pickaxe(&self, host: &mut dyn ClientHost) -> bool {
        let best = inv::find_in_hotbar(&*host, &|s| usable_pickaxe(&*host, s));
        if best.is_offhand() {
            inv::shift_click(host, best.slot);
        } else if best.is_hotbar() {
            inv::swap(host, best.slot, false);
        }
        usable_pickaxe(host, inv::main_hand(host).as_ref())
    }

    fn log_out(&self, m: &Module, host: &mut dyn ClientHost) {
        m.queue_toggle();
        let _ = host.disconnect(Some(Text::literal("[Infinity Miner] Inventory is full.")));
    }

    fn is_full(&self, host: &dyn ClientHost) -> bool {
        self.target_items.with(|targets| {
            (0..=35).all(|i| {
                let Some(stack) = inv::stack(host, i).filter(|s| s.count() > 0) else { return false };
                let max = match inv::component(host, &stack, "minecraft:max_stack_size") {
                    Some(mod_api::Tag::Int(n)) => n.max(0) as u32,
                    _ => host.max_stack_size(stack.item()).unwrap_or(1),
                };
                let wanted = inv::id_of(host, stack.item()).is_some_and(|id| targets.contains(&id));
                !(wanted && (stack.count() as u32) < max)
            })
        })
    }
}

impl Behaviour for InfinityMiner {
    fn on_activate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let scan = &api::settings().mine_scan_dropped_items;
        self.prev_mine_scan_dropped_items = scan.value();
        scan.set_value(true);
        self.home = block_position(host);
        self.repairing = false;
    }

    fn on_deactivate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        api::stop(host);
        api::settings().mine_scan_dropped_items.set_value(self.prev_mine_scan_dropped_items);
    }

    fn tick_post(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if self.is_full(host) {
            if self.walk_home.get() {
                if !api::is_walking(host) {
                    m.info(host, "Walking home.");
                    api::move_onto(host, self.home);
                } else if block_position(host) == self.home && self.log_out.get() {
                    self.log_out(m, host);
                }
            } else if self.log_out.get() {
                self.log_out(m, host);
            } else {
                m.info(host, "Inventory full, stopping process.");
                m.queue_toggle();
            }
            return;
        }

        if !self.find_pickaxe(host) {
            m.error(host, "Could not find a usable mending pickaxe.");
            m.queue_toggle();
            return;
        }

        if self.start_repairing.get() >= self.start_mining.get() {
            m.error(host, "Start mining value can't be lower than start repairing value.");
            m.queue_toggle();
            return;
        }

        if self.repairing {
            if !self.needs_repair(host) {
                m.warning(host, "Finished repairing, going back to mining.");
                self.repairing = false;
                api::settings().mine_scan_dropped_items.set_value(true);
                mine(host, &self.target_blocks);
                return;
            }
            if !api::is_mining(host) {
                mine(host, &self.repair_blocks);
            }
        } else {
            if self.needs_repair(host) {
                m.warning(host, "Pickaxe needs repair, beginning repair process");
                self.repairing = true;
                api::settings().mine_scan_dropped_items.set_value(false);
                mine(host, &self.repair_blocks);
                return;
            }
            if !api::is_mining(host) {
                mine(host, &self.target_blocks);
            }
        }
    }
}
