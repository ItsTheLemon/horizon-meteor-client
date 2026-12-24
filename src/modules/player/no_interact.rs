//! `systems.modules.player.NoInteract`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, list};
use crate::{player_ops, utils};
use mod_api::{ClientHost, EntityRef};

crate::meteor_enum!(
    enum ListMode { Whitelist => "Whitelist", Blacklist => "Blacklist" }
);
crate::meteor_enum!(
    enum HandMode { Mainhand => "Mainhand", Offhand => "Offhand", Both => "Both", None => "None" }
);
crate::meteor_enum!(
    enum InteractMode { Hit => "Hit", Interact => "Interact", Both => "Both", None => "None" }
);

impl ListMode {
    fn allows(self, contains: bool) -> bool {
        (self == ListMode::Whitelist) == contains
    }
}

impl HandMode {
    fn has(self, offhand: bool) -> bool {
        match self {
            HandMode::Both => true,
            HandMode::Mainhand => !offhand,
            HandMode::Offhand => offhand,
            HandMode::None => false,
        }
    }
}

/// Every type that extends `Animal`.
const ANIMALS: &[&str] = &[
    "armadillo",
    "axolotl",
    "bee",
    "camel",
    "camel_husk",
    "cat",
    "chicken",
    "cow",
    "donkey",
    "fox",
    "frog",
    "goat",
    "happy_ghast",
    "hoglin",
    "horse",
    "llama",
    "mooshroom",
    "mule",
    "nautilus",
    "ocelot",
    "panda",
    "parrot",
    "pig",
    "polar_bear",
    "rabbit",
    "sheep",
    "skeleton_horse",
    "sniffer",
    "strider",
    "trader_llama",
    "turtle",
    "wolf",
    "zombie_horse",
    "zombie_nautilus",
];

struct NoInteract {
    block_mine: Setting<Vec<String>>,
    block_mine_mode: Setting<ListMode>,
    block_interact: Setting<Vec<String>>,
    block_interact_mode: Setting<ListMode>,
    block_interact_hand: Setting<HandMode>,
    entity_hit: Setting<Vec<String>>,
    entity_hit_mode: Setting<ListMode>,
    entity_interact: Setting<Vec<String>>,
    entity_interact_mode: Setting<ListMode>,
    entity_interact_hand: Setting<HandMode>,
    friends: Setting<InteractMode>,
    babies: Setting<InteractMode>,
    nametagged: Setting<InteractMode>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "no-interact", "Blocks interactions with certain types of inputs."),
        NoInteract::new,
    );
}

impl NoInteract {
    fn new(settings: &Settings) -> Self {
        let b = settings.group("Blocks");
        let e = settings.group("Entities");
        let mode = |name, description| ListMode::setting(name, description, ListMode::Blacklist);
        NoInteract {
            block_mine: b.add(list(ListOf::Block, "block-mine", "Cancels block mining.", &[])),
            block_mine_mode: b.add(mode("block-mine-mode", "List mode to use for block mine.")),
            block_interact: b.add(list(ListOf::Block, "block-interact", "Cancels block interaction.", &[])),
            block_interact_mode: b.add(mode("block-interact-mode", "List mode to use for block interact.")),
            block_interact_hand: b.add(HandMode::setting(
                "block-interact-hand",
                "Cancels block interaction if performed by this hand.",
                HandMode::None,
            )),
            entity_hit: e.add(list(ListOf::EntityType, "entity-hit", "Cancel entity hitting.", &[])),
            entity_hit_mode: e.add(mode("entity-hit-mode", "List mode to use for entity hit.")),
            entity_interact: e.add(list(ListOf::EntityType, "entity-interact", "Cancel entity interaction.", &[])),
            entity_interact_mode: e.add(mode("entity-interact-mode", "List mode to use for entity interact.")),
            entity_interact_hand: e.add(HandMode::setting(
                "entity-interact-hand",
                "Cancels entity interaction if performed by this hand.",
                HandMode::None,
            )),
            friends: e.add(InteractMode::setting("friends", "Friends cancel mode.", InteractMode::None)),
            babies: e.add(InteractMode::setting("babies", "Baby entity cancel mode.", InteractMode::None)),
            nametagged: e.add(InteractMode::setting(
                "nametagged",
                "Nametagged entity cancel mode.",
                InteractMode::None,
            )),
        }
    }

    /// The part `shouldAttackEntity` and `shouldInteractEntity` share.
    fn entity_allowed(&self, host: &dyn ClientHost, e: EntityRef, which: InteractMode) -> bool {
        let on = |s: &Setting<InteractMode>| s.get() == InteractMode::Both || s.get() == which;
        let kind = utils::kind(host, e);
        if on(&self.friends) && kind == "minecraft:player" && utils::is_friend(host, e) {
            return false;
        }
        if on(&self.babies)
            && ANIMALS.contains(&kind.strip_prefix("minecraft:").unwrap_or(&kind))
            && utils::is_baby(host, e)
        {
            return false;
        }
        if on(&self.nametagged) && matches!(e.custom_name(host), Ok(Some(_))) {
            return false;
        }
        let (mode, kinds) = match which {
            InteractMode::Hit => (&self.entity_hit_mode, &self.entity_hit),
            _ => (&self.entity_interact_mode, &self.entity_interact),
        };
        mode.get().allows(kinds.with(|l| l.contains(&kind)))
    }
}

impl Behaviour for NoInteract {
    fn start_breaking_high(&mut self, _: &Module, pos: [i32; 3], _: bool) -> bool {
        let block = player_ops::block_name(pos);
        !self.block_mine_mode.get().allows(self.block_mine.with(|l| l.contains(&block)))
    }

    fn interact_block(&mut self, _: &Module, pos: [i32; 3], offhand: bool) -> bool {
        if self.block_interact_hand.get().has(offhand) {
            return true;
        }
        let block = player_ops::block_name(pos);
        !self.block_interact_mode.get().allows(self.block_interact.with(|l| l.contains(&block)))
    }

    fn attack_entity_high(&mut self, _: &Module, host: &mut dyn ClientHost, id: u32) -> bool {
        utils::entities(&*host).into_iter().find(|e| e.id() == id).is_some_and(|e| !self.entity_allowed(&*host, e, InteractMode::Hit))
    }

    fn interact_entity(&mut self, _: &Module, host: &dyn ClientHost, e: EntityRef, offhand: bool) -> bool {
        self.entity_interact_hand.get().has(offhand) || !self.entity_allowed(host, e, InteractMode::Interact)
    }
}
