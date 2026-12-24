//! `systems.modules.world.AutoShearer`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, double};
use crate::{interact, inv, utils};
use mod_api::ClientHost;

struct AutoShearer {
    distance: Setting<f64>,
    anti_break: Setting<bool>,
    rotate: Setting<bool>,
}

pub fn register() {
    crate::modules::add(Info::new(Category::World, "auto-shearer", "Automatically shears sheep."), AutoShearer::new);
}

impl AutoShearer {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        AutoShearer {
            distance: g.add(double("distance", "The maximum distance the sheep have to be to be sheared.", 5.0).min(0.0)),
            anti_break: g.add(boolean("anti-break", "Prevents shears from being broken.", false)),
            rotate: g.add(boolean("rotate", "Automatically faces towards the animal being sheared.", true)),
        }
    }
}

impl Behaviour for AutoShearer {
    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        let distance = self.distance.get();
        let sheep = utils::entities(host).into_iter().find(|&e| {
            utils::kind(host, e) == "minecraft:sheep"
                && !interact::sheared(e)
                && !utils::is_baby(host, e)
                && utils::is_within(host, e, distance)
        });
        let Some(sheep) = sheep else { return };
        let shears = inv::key(host, "minecraft:shears");
        let anti_break = self.anti_break.get();
        let max = shears.and_then(|k| host.max_damage(k)).unwrap_or(0);
        let found = inv::find_in_hotbar(host, &|s| {
            s.is_some_and(|s| Some(s.item()) == shears && (!anti_break || s.damage() + 1 < max))
        });
        if !inv::swap(host, found.slot, true) {
            return;
        }
        // with `rotate` the click waits for the movement packet that faces the sheep
        let offhand = found.is_offhand();
        let act = move |host: &mut dyn ClientHost| {
            interact::interact_entity(host, sheep, offhand);
            inv::swap_back(host);
        };
        match interact::angles_to_entity(host, sheep).filter(|_| self.rotate.get()) {
            Some((yaw, pitch)) => crate::rotations::rotate_then(yaw, pitch, -100, act),
            None => act(host),
        }
    }
}
