//! `systems.modules.world.AutoMount`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, list};
use crate::{interact, inv, utils};
use mod_api::{ClientHost, EntityRef};

struct AutoMount {
    check_saddle: Setting<bool>,
    rotate: Setting<bool>,
    entities: Setting<Vec<String>>,
}

pub fn register() {
    crate::modules::add(Info::new(Category::World, "auto-mount", "Automatically mounts entities."), AutoMount::new);
}

impl AutoMount {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        AutoMount {
            check_saddle: g.add(boolean("check-saddle", "Checks if the entity contains a saddle before mounting.", false)),
            rotate: g.add(boolean("rotate", "Faces the entity you mount.", true)),
            entities: g.add(list(ListOf::EntityType, "entities", "Rideable entities.", &[]).filter(crate::filters::rideable)),
        }
    }

    fn wanted(&self, host: &dyn ClientHost, e: EntityRef) -> bool {
        let kind = utils::kind(host, e);
        if !self.entities.with(|l| l.iter().any(|k| *k == kind)) || !utils::is_within(host, e, 4.0) {
            return false;
        }
        let needs_saddle = matches!(
            kind.as_str(),
            "minecraft:pig" | "minecraft:skeleton_horse" | "minecraft:strider" | "minecraft:zombie_horse"
        );
        if needs_saddle && !utils::is_saddled(host, e) {
            return false;
        }
        let llama = matches!(kind.as_str(), "minecraft:llama" | "minecraft:trader_llama");
        let mob = host.mob(e).is_some();
        llama || !mob || !self.check_saddle.get() || utils::is_saddled(host, e)
    }
}

impl Behaviour for AutoMount {
    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        let Some(me) = utils::me(host) else { return };
        if me.is_passenger(host).unwrap_or(false) || me.is_crouching(host).unwrap_or(false) {
            return;
        }
        // any `SpawnEggItem`
        if inv::main_hand(host).is_some_and(|s| inv::id_of(host, s.item()).is_some_and(|id| id.ends_with("_spawn_egg"))) {
            return;
        }
        let Some(entity) = utils::entities(host).into_iter().find(|&e| e != me && self.wanted(host, e)) else { return };
        // with `rotate` the click waits for the movement packet that faces the entity
        match interact::angles_to_entity(host, entity).filter(|_| self.rotate.get()) {
            Some((yaw, pitch)) => crate::rotations::rotate_then(yaw, pitch, -100, move |host| {
                interact::interact_entity(host, entity, false);
            }),
            None => interact::interact_entity(host, entity, false),
        }
    }
}
