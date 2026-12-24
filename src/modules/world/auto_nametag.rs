//! `systems.modules.world.AutoNametag`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, double, list};
use crate::utils::{self, SortPriority};
use crate::{interact, inv};
use mod_api::{ClientHost, EntityRef};

struct AutoNametag {
    entities: Setting<Vec<String>>,
    range: Setting<f64>,
    priority: Setting<SortPriority>,
    renametag: Setting<bool>,
    rotate: Setting<bool>,
    cooldowns: Vec<(EntityRef, i32)>,
}

pub fn register() {
    crate::modules::add(
        Info::new(
            Category::World,
            "auto-nametag",
            "Automatically uses nametags on entities without a nametag. WILL nametag ALL entities in the specified distance.",
        ),
        AutoNametag::new,
    );
}

impl AutoNametag {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        AutoNametag {
            entities: g.add(list(ListOf::EntityType, "entities", "Which entities to nametag.", &[])),
            range: g.add(
                double("range", "The maximum range an entity can be to be nametagged.", 5.0).min(0).slider_max(6),
            ),
            priority: g.add(SortPriority::setting("priority", "Priority sort", SortPriority::LowestDistance)),
            renametag: g.add(boolean("renametag", "Allows already nametagged entities to be renamed.", true)),
            rotate: g.add(boolean("rotate", "Automatically faces towards the mob being nametagged.", true)),
            cooldowns: Vec::new(),
        }
    }
}

impl Behaviour for AutoNametag {
    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.cooldowns.clear();
    }

    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let tag = inv::key(host, "minecraft:name_tag");
        let found = inv::find_in_hotbar(host, &|s| s.map(|s| s.item()) == tag && tag.is_some());
        if !found.found() {
            m.error(host, "No Nametag in Hotbar");
            m.queue_toggle();
            return;
        }
        let target = {
            let good = |e: EntityRef| {
                let kind = utils::kind(host, e);
                if !utils::is_within(host, e, self.range.get()) || !self.entities.with(|l| l.iter().any(|k| *k == kind)) {
                    return false;
                }
                if let Ok(Some(_)) = e.custom_name(host) {
                    // Java compares with the tag's display name, which is in square brackets,
                    // so a renamed entity is only skipped while `renametag` is off.
                    if !self.renametag.get() {
                        return false;
                    }
                }
                !self.cooldowns.iter().any(|(c, _)| *c == e)
            };
            utils::target(host, &good, self.priority.get())
        };
        let Some(target) = target else { return };
        inv::swap(host, found.slot, true);
        // with `rotate` the click waits for the movement packet that faces the entity
        let offhand = found.is_offhand();
        let act = move |host: &mut dyn ClientHost| {
            interact::interact_entity(host, target, offhand);
            inv::swap_back(host);
        };
        match interact::angles_to_entity(host, target).filter(|_| self.rotate.get()) {
            Some((yaw, pitch)) => crate::rotations::rotate_then(yaw, pitch, -100, act),
            None => act(host),
        }
        self.cooldowns.push((target, 20));
    }

    fn tick_post(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        for (_, ticks) in &mut self.cooldowns {
            *ticks -= 1;
        }
        self.cooldowns.retain(|(_, ticks)| *ticks > 0);
    }
}
