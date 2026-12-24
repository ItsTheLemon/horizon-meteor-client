//! `systems.modules.combat.AutoWeapon`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, int};
use crate::{damage, inv, mobs, utils};
use mod_api::{ClientHost, EntityRef};

crate::meteor_enum! {
    pub enum Weapon { Sword => "Sword", Axe => "Axe" }
}

struct AutoWeapon {
    weapon: Setting<Weapon>,
    threshold: Setting<i32>,
    anti_break: Setting<bool>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "auto-weapon", "Finds the best weapon to use in your hotbar."),
        AutoWeapon::new,
    );
}

impl AutoWeapon {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        AutoWeapon {
            weapon: g.add(Weapon::setting("weapon", "What type of weapon to use.", Weapon::Sword)),
            threshold: g.add(int(
                "threshold",
                "If the non-preferred weapon produces this much damage this will favor it over your preferred weapon.",
                4,
            )),
            anti_break: g.add(boolean("anti-break", "Prevents you from breaking your weapon.", false)),
        }
    }

    fn best_weapon(&self, host: &dyn ClientHost, target: EntityRef) -> i32 {
        let selected = inv::selected(host);
        let (mut slot_s, mut slot_a) = (selected, selected);
        let (mut damage_s, mut damage_a) = (0.0, 0.0);
        for i in 0..9 {
            let stack = inv::stack(host, i);
            let sword = inv::in_tag(host, stack.as_ref(), "minecraft:swords");
            let axe = inv::in_tag(host, stack.as_ref(), "minecraft:axes");
            if !sword && !axe {
                continue;
            }
            let left = stack.as_ref().and_then(|s| inv::durability_left(host, s)).unwrap_or(0);
            if self.anti_break.get() && left <= 10 {
                continue;
            }
            let damage = f64::from(damage::attack_with(host, target, stack.as_ref()));
            let (best, slot) = if sword { (&mut damage_s, &mut slot_s) } else { (&mut damage_a, &mut slot_a) };
            if damage > *best {
                (*best, *slot) = (damage, i);
            }
        }
        let threshold = f64::from(self.threshold.get());
        match self.weapon.get() {
            Weapon::Sword if threshold > damage_a - damage_s => slot_s,
            Weapon::Axe if threshold > damage_s - damage_a => slot_a,
            Weapon::Sword if threshold < damage_a - damage_s => slot_a,
            Weapon::Axe if threshold < damage_s - damage_a => slot_s,
            _ => selected,
        }
    }
}

impl Behaviour for AutoWeapon {
    fn attack_entity(&mut self, _: &Module, host: &mut dyn ClientHost, id: u32) -> bool {
        let target = utils::entities(host).into_iter().find(|e| e.id() == id && mobs::is_living(host, *e));
        if let Some(target) = target {
            let slot = self.best_weapon(host, target);
            inv::swap(host, slot, false);
        }
        false
    }
}
