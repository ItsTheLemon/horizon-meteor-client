//! `systems.modules.combat.Hitboxes`, with the picking half in src/native/game.rs and src/mixin/combat/hitbox_*.rs.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, double, list};
use crate::{inv, utils};
use mod_api::ClientHost;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

thread_local! {
    /// What `getEntityValue` gives for each entity of the level, by its network id.
    static VALUES: RefCell<HashMap<u32, f64>> = RefCell::default();
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    /// The player's box around the eye: the half width, and how far it goes below and above.
    static BODY: Cell<[f64; 3]> = const { Cell::new([0.3, 1.62, 0.18]) };
    static OWN: Cell<f64> = const { Cell::new(0.0) };
}

/// Whether any box is changed at all.
pub fn active() -> bool {
    ACTIVE.get()
}

/// `getEntityValue` of the entity with this network id.
pub fn value(id: u32) -> f64 {
    VALUES.with_borrow(|v| v.get(&id).copied().unwrap_or(0.0))
}

/// `getEntityValue` of the local player.
pub fn own_value() -> f64 {
    OWN.get()
}

pub fn body() -> [f64; 3] {
    BODY.get()
}

struct Hitboxes {
    entities: Setting<Vec<String>>,
    value: Setting<f64>,
    ignore_friends: Setting<bool>,
    only_on_weapon: Setting<bool>,
    /// sword, axe, pickaxe, shovel, hoe, mace, spear, trident
    weapons: [Setting<bool>; 8],
}

pub fn register() {
    crate::modules::add(Info::new(Category::Combat, "hitboxes", "Expands an entity's hitboxes."), Hitboxes::new);
}

impl Hitboxes {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let w = settings.group("Weapon Options");
        let entities = g.add(list(ListOf::EntityType, "entities", "Which entities to target.", &["minecraft:player"]));
        let value = g.add(double("expand", "How much to expand the hitbox of the entity.", 0.5));
        let ignore_friends = g.add(boolean("ignore-friends", "Doesn't expand the hitboxes of friends.", true));
        let only_on_weapon =
            w.add(boolean("only-on-weapon", "Only modifies hitbox when holding a weapon in hand.", false));
        let weapons = [
            ("sword", "Enable when holding a sword."),
            ("axe", "Enable when holding an axe."),
            ("pickaxe", "Enable when holding a pickaxe."),
            ("shovel", "Enable when holding a shovel."),
            ("hoe", "Enable when holding a hoe."),
            ("mace", "Enable when holding a mace."),
            ("spear", "Enable when holding a spear."),
            ("trident", "Enable when holding a trident."),
        ]
        .map(|(name, description)| {
            let only = only_on_weapon.clone();
            w.add(boolean(name, description, true).visible(move || only.get()))
        });
        Hitboxes { entities, value, ignore_friends, only_on_weapon, weapons }
    }

    fn test_weapon(&self, host: &dyn ClientHost) -> bool {
        if !self.only_on_weapon.get() {
            return true;
        }
        let stack = inv::main_hand(host);
        let stack = stack.as_ref();
        let tag = |t: &str| inv::in_tag(host, stack, t);
        let [sword, axe, pickaxe, shovel, hoe, mace, spear, trident] = &self.weapons;
        (sword.get() && tag("minecraft:swords"))
            || (axe.get() && tag("minecraft:axes"))
            || (pickaxe.get() && tag("minecraft:pickaxes"))
            || (shovel.get() && tag("minecraft:shovels"))
            || (hoe.get() && tag("minecraft:hoes"))
            || (mace.get() && inv::is(host, stack, "minecraft:mace"))
            || (spear.get() && tag("minecraft:spears"))
            || (trident.get() && inv::is(host, stack, "minecraft:trident"))
    }

    /// Java asks `getEntityValue` at every pick; here the answers are written down twice a tick.
    fn refresh(&self, host: &dyn ClientHost) {
        let v = self.value.get();
        let mut values = HashMap::new();
        OWN.set(0.0);
        if v != 0.0 && self.test_weapon(host) {
            let wanted = self.entities.get();
            let friends = self.ignore_friends.get();
            let me = utils::me(host);
            for e in utils::entities(host) {
                if !wanted.contains(&utils::kind(host, e)) || (friends && utils::is_friend(host, e)) {
                    continue;
                }
                if Some(e) == me {
                    OWN.set(v);
                }
                values.insert(e.id(), v);
            }
        }
        if let Some([lo, hi]) = utils::me(host).and_then(|me| me.bounding_box(host)) {
            let eye = crate::player::eye(host);
            BODY.set([(hi[0] - lo[0]) / 2.0, eye[1] - lo[1], hi[1] - eye[1]]);
        }
        ACTIVE.set(!values.is_empty());
        VALUES.set(values);
    }
}

fn clear() {
    ACTIVE.set(false);
    OWN.set(0.0);
    VALUES.take();
}

impl Behaviour for Hitboxes {
    fn on_activate(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.refresh(host);
    }

    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        clear();
    }

    fn game_left(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        clear();
    }

    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.refresh(host);
    }

    fn tick_post(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.refresh(host);
    }
}
