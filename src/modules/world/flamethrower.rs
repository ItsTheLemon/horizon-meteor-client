//! `systems.modules.world.Flamethrower`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, double, int, list};
use crate::{interact, inv, utils};
use mod_api::{ClientHost, EntityRef};

struct Flamethrower {
    pending: Option<(EntityRef, bool)>,
    distance: Setting<f64>,
    anti_break: Setting<bool>,
    put_out_fire: Setting<bool>,
    babies: Setting<bool>,
    interval: Setting<i32>,
    rotate: Setting<bool>,
    entities: Setting<Vec<String>>,
    ticks: i32,
}

pub fn register() {
    crate::modules::add(Info::new(Category::World, "flamethrower", "Ignites every alive piece of food."), Flamethrower::new);
}

const FOOD: &[&str] = &["minecraft:pig", "minecraft:cow", "minecraft:sheep", "minecraft:chicken", "minecraft:rabbit"];

impl Flamethrower {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        Flamethrower {
            pending: None,
            distance: g.add(double("distance", "The maximum distance the animal has to be to be roasted.", 5.0).min(0.0)),
            anti_break: g.add(boolean("anti-break", "Prevents flint and steel from being broken.", false)),
            put_out_fire: g.add(boolean(
                "put-out-fire",
                "Tries to put out the fire when animal is low health, so the items don't burn.",
                true,
            )),
            babies: g.add(boolean("target-babies", "If checked babies will also be killed.", false)),
            interval: g.add(int("tick-interval", "", 5)),
            rotate: g.add(boolean("rotate", "Automatically faces towards the animal roasted.", true)),
            entities: g.add(list(ListOf::EntityType, "entities", "Entities to cook.", FOOD)),
            ticks: 0,
        }
    }

    fn rotated_to(&mut self, host: &dyn ClientHost) {
        if let Some((animal, offhand)) = self.pending {
            self.interact(host, animal, offhand);
        }
    }

    fn interact(&mut self, host: &dyn ClientHost, animal: EntityRef, offhand: bool) {
        let (Some(level), Some(at)) = (host.client_session().client_level(), animal.position(host)) else { return };
        let pos = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
        let below = [pos[0], pos[1] - 1, pos[2]];
        let block = |p| level.block(host, p).map(|b| b.id(host).to_string()).unwrap_or_default();
        let (here, bottom) = (block(pos), block(below));
        if here == "minecraft:water" || bottom == "minecraft:water" || bottom == "minecraft:dirt_path" {
            return;
        }
        if here == "minecraft:grass_block" {
            interact::break_block(host, pos, true);
        }
        let health = crate::mobs::health(host, animal);
        if self.put_out_fire.get() && health.is_some_and(|h| h < 2.0) {
            interact::break_block(host, pos, true);
            for (x, z) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                interact::break_block(host, [pos[0] + x, pos[1], pos[2] + z], true);
            }
        } else if self.ticks >= self.interval.get() && !animal.is_on_fire(host).unwrap_or(false) {
            let point = [at[0], at[1] - 1.0, at[2]];
            interact::use_item_on(below, [0, 1, 0], point, offhand);
            self.ticks = 0;
        }
        inv::swap_back(host);
    }
}

/// `Entity.isInRain`: rain at its feet or at the top of its box.
fn in_rain(host: &dyn ClientHost, e: EntityRef) -> bool {
    let (Some(level), Some(at)) = (host.client_session().client_level(), e.position(host)) else { return false };
    let top = e.bounding_box(host).map_or(at[1], |[_, max]| max[1]);
    let pos = |y: f64| [at[0].floor() as i32, y.floor() as i32, at[2].floor() as i32];
    [at[1], top].into_iter().any(|y| level.is_raining_at(host, pos(y)).unwrap_or(false))
}

impl Behaviour for Flamethrower {
    fn rotated(&mut self, _: &Module, host: &mut dyn ClientHost, _: i32) {
        self.rotated_to(host);
    }
    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.ticks += 1;
        let me = utils::player_entity(host);
        let distance = self.distance.get();
        let target = utils::entities(host).into_iter().find(|&e| {
            let kind = utils::kind(host, e);
            Some(e) != me
                && self.entities.with(|l| l.iter().any(|k| *k == kind))
                && utils::is_within(host, e, distance)
                && e.is_alive(host).unwrap_or(false)
                && !e.is_in_water(host).unwrap_or(false)
                && !in_rain(host, e)
                && !crate::interact::mob_flags(e).is_some_and(|f| f.in_powder_snow || f.fire_immune)
                && (self.babies.get() || !utils::is_baby(host, e))
        });
        let Some(target) = target else { return };
        let flint = inv::key(host, "minecraft:flint_and_steel");
        let charge = inv::key(host, "minecraft:fire_charge");
        let anti_break = self.anti_break.get();
        let max = flint.and_then(|k| host.max_damage(k)).unwrap_or(0);
        let found = inv::find_in_hotbar(host, &|s| {
            s.is_some_and(|s| {
                Some(s.item()) == charge || (Some(s.item()) == flint && (!anti_break || s.damage() + 1 < max))
            })
        });
        if !inv::swap(host, found.slot, true) {
            return;
        }
        // with `rotate` the rest waits for the movement packet that faces the entity
        self.pending = Some((target, found.is_offhand()));
        let angles = target.block_position(host).and_then(|p| interact::angles_to(host, p));
        match angles.filter(|_| self.rotate.get()) {
            Some((yaw, pitch)) => {
                crate::rotations::rotate_with(yaw, pitch, -100, false, Some(crate::rotations::call("flamethrower", 0)));
            }
            None => self.rotated_to(host),
        }
    }
}
