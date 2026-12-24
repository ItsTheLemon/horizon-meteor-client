//! `systems.modules.player.ChestSwap`.
use crate::inv;
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean};
use mod_api::{ClientHost, ItemStack, Tag};

crate::meteor_enum!(
    enum Chestplate {
        Diamond => "Diamond",
        Netherite => "Netherite",
        PreferDiamond => "PreferDiamond",
        PreferNetherite => "PreferNetherite",
    }
);

const CHEST: i32 = 38;
const DIAMOND: &str = "minecraft:diamond_chestplate";
const NETHERITE: &str = "minecraft:netherite_chestplate";

#[derive(Clone)]
struct ChestSwap {
    chestplate: Setting<Chestplate>,
    stay_on: Setting<bool>,
    close_inventory: Setting<bool>,
}

thread_local! {
    static MODULE: std::cell::RefCell<Option<ChestSwap>> = const { std::cell::RefCell::new(None) };
}

/// `Modules.get().get(ChestSwap.class).swap()`.
pub fn swap(host: &mut dyn ClientHost) {
    if let Some(module) = MODULE.with_borrow(Clone::clone) {
        module.swap(host);
    }
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "chest-swap", "Automatically swaps between a chestplate and an elytra."),
        |settings: &Settings| {
            let g = settings.default_group();
            let module = ChestSwap {
                chestplate: g.add(Chestplate::setting(
                    "chestplate",
                    "Which type of chestplate to swap to.",
                    Chestplate::PreferNetherite,
                )),
                stay_on: g.add(boolean("stay-on", "Stays on and activates when you turn it off.", false)),
                close_inventory: g.add(boolean("close-inventory", "Sends inventory close after swap.", true)),
            };
            MODULE.set(Some(module.clone()));
            module
        },
    );
}

fn glider(host: &dyn ClientHost, stack: Option<&ItemStack>) -> bool {
    stack.is_some_and(|s| inv::component(host, s, "minecraft:glider").is_some())
}

/// `EQUIPPABLE` on the chest.
fn chestplate(host: &dyn ClientHost, stack: Option<&ItemStack>) -> bool {
    let Some(Tag::Compound(c)) = stack.and_then(|s| inv::component(host, s, "minecraft:equippable")) else {
        return false;
    };
    c.iter().any(|(k, v)| k.to_string_lossy() == "slot" && matches!(v, Tag::String(s) if s.to_string_lossy() == "chest"))
}

impl ChestSwap {
    /// `swap()`; other modules call it through [`swap`].
    fn swap(&self, host: &mut dyn ClientHost) {
        let current = inv::stack(&*host, CHEST);
        if glider(&*host, current.as_ref()) {
            self.equip_chestplate(host);
        } else if chestplate(&*host, current.as_ref()) || !self.equip_chestplate(host) {
            self.equip_elytra(host);
        }
    }

    fn equip_chestplate(&self, host: &mut dyn ClientHost) -> bool {
        let mut best = None;
        for i in 0..36 {
            let Some(id) = inv::stack(&*host, i).and_then(|s| inv::id_of(&*host, s.item())) else { continue };
            let (diamond, netherite) = (id == DIAMOND, id == NETHERITE);
            let (take, done) = match self.chestplate.get() {
                Chestplate::Diamond => (diamond, diamond),
                Chestplate::Netherite => (netherite, netherite),
                Chestplate::PreferDiamond => (diamond || netherite, diamond),
                Chestplate::PreferNetherite => (diamond || netherite, netherite),
            };
            if take {
                best = Some(i);
            }
            if done {
                break;
            }
        }
        if let Some(slot) = best {
            self.equip(host, slot);
        }
        best.is_some()
    }

    fn equip_elytra(&self, host: &mut dyn ClientHost) {
        for i in 0..36 {
            if glider(&*host, inv::stack(&*host, i).as_ref()) {
                self.equip(host, i);
                break;
            }
        }
    }

    fn equip(&self, host: &mut dyn ClientHost, slot: i32) {
        inv::move_(host, slot, CHEST);
        if self.close_inventory.get() {
            // ServerboundContainerClosePacket(0)
            if let Ok(id) = mod_api::Identifier::parse("minecraft:container_close") {
                let _ = host.send_packet(mod_api::ServerboundPlayPacket::new(id, vec![0]));
            }
        }
    }
}

impl Behaviour for ChestSwap {
    fn on_activate(&mut self, m: &Module, host: &mut dyn ClientHost) {
        self.swap(host);
        if !self.stay_on.get() {
            m.queue_toggle();
        }
    }

    fn on_deactivate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if self.stay_on.get() {
            self.swap(host);
        }
    }

    fn toggled_message(&self, m: &Module) -> Option<String> {
        (!self.stay_on.get()).then(|| format!("Triggered (highlight){}(default).", m.title))
    }
}
