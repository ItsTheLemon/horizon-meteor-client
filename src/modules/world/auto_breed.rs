//! `systems.modules.world.AutoBreed`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, double, int, list};
use crate::{interact, inv, utils};
use mod_api::{ClientHost, EntityRef, Identifier};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

crate::meteor_enum!(
    enum HandChoice { Main => "MAIN_HAND", Off => "OFF_HAND" }
);
crate::meteor_enum!(
    enum Age { Baby => "Baby", Adult => "Adult", Both => "Both" }
);

const ENTITIES: &[&str] = &[
    "minecraft:horse", "minecraft:donkey", "minecraft:cow", "minecraft:mooshroom", "minecraft:sheep",
    "minecraft:pig", "minecraft:chicken", "minecraft:wolf", "minecraft:cat", "minecraft:ocelot",
    "minecraft:rabbit", "minecraft:llama", "minecraft:turtle", "minecraft:panda", "minecraft:fox",
    "minecraft:bee", "minecraft:strider", "minecraft:hoglin",
];

struct AutoBreed {
    entities: Setting<Vec<String>>,
    range: Setting<f64>,
    hand: Setting<HandChoice>,
    age: Setting<Age>,
    continuous: Setting<bool>,
    interval: Setting<i32>,
    fed: Rc<RefCell<Vec<(EntityRef, i32)>>>,
    tick: Rc<Cell<i32>>,
}

pub fn register() {
    crate::modules::add(Info::new(Category::World, "auto-breed", "Automatically breeds specified animals."), AutoBreed::new);
}

/// The item tag `Animal.isFood` asks for each animal.
fn food_tag(kind: &str) -> Option<&'static str> {
    Some(match kind.strip_prefix("minecraft:")? {
        "horse" | "donkey" | "mule" => "minecraft:horse_food",
        "cow" | "mooshroom" => "minecraft:cow_food",
        "sheep" => "minecraft:sheep_food",
        "pig" => "minecraft:pig_food",
        "chicken" => "minecraft:chicken_food",
        "wolf" => "minecraft:wolf_food",
        "cat" => "minecraft:cat_food",
        "ocelot" => "minecraft:ocelot_food",
        "rabbit" => "minecraft:rabbit_food",
        "llama" | "trader_llama" => "minecraft:llama_food",
        "turtle" => "minecraft:turtle_food",
        "panda" => "minecraft:panda_food",
        "fox" => "minecraft:fox_food",
        "bee" => "minecraft:bee_food",
        "strider" => "minecraft:strider_food",
        "hoglin" => "minecraft:hoglin_food",
        "goat" => "minecraft:goat_food",
        "frog" => "minecraft:frog_food",
        "axolotl" => "minecraft:axolotl_food",
        "camel" | "camel_husk" => "minecraft:camel_food",
        "sniffer" => "minecraft:sniffer_food",
        "armadillo" => "minecraft:armadillo_food",
        "happy_ghast" => "minecraft:happy_ghast_food",
        "nautilus" | "zombie_nautilus" => "minecraft:nautilus_food",
        _ => return None,
    })
}

fn is_food(host: &dyn ClientHost, kind: &str, stack: Option<&mod_api::ItemStack>) -> bool {
    let (Some(tag), Some(stack)) = (food_tag(kind), stack) else { return false };
    let Some(key) = Identifier::parse(tag).ok().and_then(|id| host.tags().key(&id)) else { return false };
    host.tags().is_in_tag(stack.item(), key).unwrap_or(false)
}

impl AutoBreed {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let entities = g.add(list(ListOf::EntityType, "entities", "Entities to breed.", ENTITIES).filter(crate::filters::attackable));
        let range = g.add(double("range", "How far away the animals can be to be bred.", 4.5).min(0));
        let hand = g.add(HandChoice::setting("hand-for-breeding", "The hand to use for breeding.", HandChoice::Main));
        let age = g.add(Age::setting(
            "mob-age-filter",
            "Determines the age of the mobs to target (baby, adult, or both).",
            Age::Adult,
        ));
        let continuous = g.add(boolean(
            "continuous-breeding",
            "Whether to feed the same animal again after a certain time period.",
            false,
        ));
        let c = continuous.clone();
        let interval = g.add(
            int("breeding-interval", "Determines how often the same animal is fed in ticks.", 6600)
                .min(1)
                .slider_max(24000)
                .visible(move || c.get()),
        );
        AutoBreed { entities, range, hand, age, continuous, interval, fed: Rc::default(), tick: Rc::default() }
    }
}

impl Behaviour for AutoBreed {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.fed.borrow_mut().clear();
        self.tick.set(0);
    }

    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        let off = self.hand.get() == HandChoice::Off;
        let held = if off { inv::off_hand(host) } else { inv::main_hand(host) };
        let found = utils::entities(host).into_iter().find(|&e| {
            let kind = utils::kind(host, e);
            let baby = utils::is_baby(host, e);
            host.entity_type_is_animal(&kind)
                && self.entities.with(|l| l.iter().any(|k| *k == kind))
                && match self.age.get() {
                    Age::Baby => baby,
                    Age::Adult => !baby,
                    Age::Both => true,
                }
                && !self.fed.borrow().iter().any(|(f, _)| *f == e)
                && utils::is_within(host, e, self.range.get())
                && is_food(host, &kind, held.as_ref())
        });
        if let Some(animal) = found
            && let Some((yaw, pitch)) = interact::angles_to_entity(host, animal)
        {
            // fed once the movement packet that faces the animal is out
            let (fed, tick) = (self.fed.clone(), self.tick.clone());
            crate::rotations::rotate_then(yaw, pitch, -100, move |host: &mut dyn ClientHost| {
                interact::interact_entity(host, animal, off);
                crate::game::interact_swing(off, crate::game::SwingMode::Client);
                fed.borrow_mut().push((animal, tick.get()));
            });
        }
        if self.continuous.get() {
            let oldest = self.tick.get() - self.interval.get();
            let mut fed = self.fed.borrow_mut();
            while fed.first().is_some_and(|(_, at)| *at < oldest) {
                fed.remove(0);
            }
            self.tick.set(self.tick.get() + 1);
        }
    }
}
