//! `systems.modules.combat.KillAura`.
use crate::pathing;
use crate::game::{self, SwingMode};
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, double, int, list};
use crate::utils::{self, SortPriority};
use crate::{interact, inv, mobs, player, rotations, tick_rate};
use mod_api::{ClientHost, CrosshairTarget, EntityRef, GameMode, ItemStack};
use std::cell::Cell;

crate::meteor_enum! {
    pub enum AttackItems { Weapons => "Weapons", All => "All" }
}
crate::meteor_enum! {
    pub enum RotationMode { Always => "Always", OnHit => "OnHit", None => "None" }
}
crate::meteor_enum! {
    pub enum ShieldMode { Ignore => "Ignore", Break => "Break", None => "None" }
}
crate::meteor_enum! {
    /// `utils.entity.EntityAgeTest`
    pub enum EntityAgeTest { Baby => "Baby", Adult => "Adult", Both => "Both" }
}

impl EntityAgeTest {
    fn test(self, host: &dyn ClientHost, e: EntityRef) -> bool {
        match self {
            EntityAgeTest::Baby => utils::is_baby(host, e),
            EntityAgeTest::Adult => !utils::is_baby(host, e),
            EntityAgeTest::Both => true,
        }
    }
}

const FILTER: [&str; 8] = [
    "minecraft:diamond_sword",
    "minecraft:diamond_axe",
    "minecraft:diamond_pickaxe",
    "minecraft:diamond_shovel",
    "minecraft:diamond_hoe",
    "minecraft:mace",
    "minecraft:diamond_spear",
    "minecraft:trident",
];

/// The subclasses of `AgeableMob` but the frog and the parrot, which Java leaves out. The hoglin is asked before.
const AGEABLE: [&str; 39] = [
    "pig", "cow", "mooshroom", "sheep", "chicken", "rabbit", "horse", "donkey", "mule", "llama", "trader_llama",
    "goat", "panda", "polar_bear", "fox", "wolf", "cat", "ocelot", "bee", "turtle", "armadillo", "axolotl", "squid",
    "glow_squid", "dolphin", "villager", "wandering_trader", "slime", "magma_cube", "sulfur_cube", "strider", "camel",
    "camel_husk", "sniffer", "happy_ghast", "nautilus", "zombie_nautilus", "zombie_horse", "skeleton_horse",
];

pub fn is_ageable(kind: &str) -> bool {
    AGEABLE.contains(&kind.strip_prefix("minecraft:").unwrap_or(kind))
}

thread_local! {
    static SWITCH_TIMER: Cell<i32> = const { Cell::new(0) };
    /// The `switch-delay` setting while the module listens.
    static SWITCH_DELAY: Cell<Option<i32>> = const { Cell::new(None) };
    static TARGET: Cell<Option<EntityRef>> = const { Cell::new(None) };
}

/// `getTarget()`: the first of the targets.
pub fn target() -> Option<EntityRef> {
    TARGET.get()
}

/// `onSendPacket` for a `ServerboundSetCarriedItemPacket`; the attack below sends one itself.
pub fn carried_item_sent() {
    if let Some(delay) = SWITCH_DELAY.get() {
        SWITCH_TIMER.set(delay);
    }
}

struct KillAura {
    attack_when_holding: Setting<AttackItems>,
    weapons: Setting<Vec<String>>,
    rotation: Setting<RotationMode>,
    auto_switch: Setting<bool>,
    swap_back: Setting<bool>,
    shield_mode: Setting<ShieldMode>,
    only_on_click: Setting<bool>,
    only_on_look: Setting<bool>,
    pause_on_combat: Setting<bool>,
    was_pathing: bool,
    entities: Setting<Vec<String>>,
    priority: Setting<SortPriority>,
    max_targets: Setting<i32>,
    range: Setting<f64>,
    walls_range: Setting<f64>,
    passive_age: Setting<EntityAgeTest>,
    hostile_age: Setting<EntityAgeTest>,
    ignore_named: Setting<bool>,
    ignore_passive: Setting<bool>,
    ignore_tamed: Setting<bool>,
    pause_on_lag: Setting<bool>,
    pause_on_use: Setting<bool>,
    pause_on_ca: Setting<bool>,
    tps_sync: Setting<bool>,
    custom_delay: Setting<bool>,
    hit_delay: Setting<i32>,
    switch_delay: Setting<i32>,
    targets: Vec<EntityRef>,
    hit_timer: i32,
    attacking: bool,
    swapped: bool,
    previous_slot: i32,
    name: Option<String>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "kill-aura", "Attacks specified entities around you."),
        KillAura::new,
    );
}

impl KillAura {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let t = settings.group("Targeting");
        let d = settings.group("Timing");
        let attack_when_holding = g.add(AttackItems::setting(
            "attack-when-holding",
            "Only attacks an entity when a specified item is in your hand.",
            AttackItems::Weapons,
        ));
        let holding = attack_when_holding.clone();
        let weapons = g.add(
            list(
                ListOf::Item,
                "selected-weapon-types",
                "Which types of weapons to attack with (if you select the diamond sword, any type of sword may be used to attack).",
                &["minecraft:diamond_sword", "minecraft:diamond_axe", "minecraft:trident"],
            )
            .filter(|_, id| FILTER.contains(&id))
            .visible(move || holding.get() == AttackItems::Weapons),
        );
        let rotation = g.add(RotationMode::setting(
            "rotate",
            "Determines when you should rotate towards the target.",
            RotationMode::Always,
        ));
        let auto_switch =
            g.add(boolean("auto-switch", "Switches to an acceptable weapon when attacking the target.", false));
        let switch = auto_switch.clone();
        let swap_back = g.add(
            boolean("swap-back", "Switches to your previous slot when done attacking the target.", false)
                .visible(move || switch.get()),
        );
        let shield_mode = g.add(ShieldMode::setting(
            "shield-mode",
            "What to do when your target is blocking with a shield:\n- Ignore: Don't attack them if they are blocking\n- Break: Swap to an axe to disable the shield (Only if Auto Switch is enabled)\n- None: Attack them as normal\n",
            ShieldMode::None,
        ));
        let only_on_click = g.add(boolean("only-on-click", "Only attacks when holding left click.", false));
        let only_on_look = g.add(boolean("only-on-look", "Only attacks when looking at an entity.", false));
        let pause_on_combat = g.add(boolean(
            "pause-baritone",
            "Freezes Baritone temporarily until you are finished attacking the entity.",
            true,
        ));
        let look = only_on_look.clone();
        let custom_delay_of = |s: &Setting<bool>| {
            let s = s.clone();
            move || s.get()
        };
        let entities = t.add(
            list(ListOf::EntityType, "entities", "Entities to attack.", &["minecraft:player"])
                .filter(|_, id| crate::utils::is_attackable(id)),
        );
        let priority =
            t.add(SortPriority::setting("priority", "How to filter targets within range.", SortPriority::ClosestAngle));
        let max_targets = t.add(
            int("max-targets", "How many entities to target at once.", 1).min(1).slider(1, 5).visible(move || !look.get()),
        );
        let range =
            t.add(double("range", "The maximum range the entity can be to attack it.", 4.5).min(0).slider_max(6));
        let walls_range = t.add(
            double("walls-range", "The maximum range the entity can be attacked through walls.", 3.5).min(0).slider_max(6),
        );
        let passive_age = t.add(EntityAgeTest::setting(
            "passive-mob-age-filter",
            "Determines the age of passive mobs to target (animals, villagers).",
            EntityAgeTest::Adult,
        ));
        let hostile_age = t.add(EntityAgeTest::setting(
            "hostile-mob-age-filter",
            "Determines the age of hostile mobs to target (zombies, piglins, hoglins, zoglins).",
            EntityAgeTest::Both,
        ));
        let ignore_named = t.add(boolean("ignore-named", "Whether or not to attack mobs with a name.", false));
        let ignore_passive = t.add(boolean(
            "ignore-passive",
            "Will only attack sometimes passive mobs if they are targeting you.",
            true,
        ));
        let ignore_tamed = t.add(boolean("ignore-tamed", "Will avoid attacking mobs you tamed.", false));
        let pause_on_lag = d.add(boolean("pause-on-lag", "Pauses if the server is lagging.", true));
        let pause_on_use = d.add(boolean("pause-on-use", "Does not attack while using an item.", false));
        let pause_on_ca = d.add(boolean("pause-on-CA", "Does not attack while CA is placing.", true));
        let tps_sync = d.add(boolean("TPS-sync", "Tries to sync attack delay with the server's TPS.", true));
        let custom_delay =
            d.add(boolean("custom-delay", "Use a custom delay instead of the vanilla cooldown.", false));
        let hit_delay = d.add(
            int("hit-delay", "How fast you hit the entity in ticks.", 11)
                .min(0)
                .slider_max(60)
                .visible(custom_delay_of(&custom_delay)),
        );
        let switch_delay = d.add(
            int("switch-delay", "How many ticks to wait before hitting an entity after switching hotbar slots.", 0)
                .min(0)
                .slider_max(10),
        );
        KillAura {
            attack_when_holding,
            weapons,
            rotation,
            auto_switch,
            swap_back,
            shield_mode,
            only_on_click,
            only_on_look,
            pause_on_combat,
            was_pathing: false,
            entities,
            priority,
            max_targets,
            range,
            walls_range,
            passive_age,
            hostile_age,
            ignore_named,
            ignore_passive,
            ignore_tamed,
            pause_on_lag,
            pause_on_use,
            pause_on_ca,
            tps_sync,
            custom_delay,
            hit_delay,
            switch_delay,
            targets: Vec::new(),
            hit_timer: 0,
            attacking: false,
            swapped: false,
            previous_slot: 0,
            name: None,
        }
    }

    fn set_targets(&mut self, host: &dyn ClientHost, targets: Vec<EntityRef>) {
        TARGET.set(targets.first().copied());
        self.name = targets.first().map(|t| utils::entity_name(host, *t));
        self.targets = targets;
    }

    fn stop_attacking(&mut self, host: &dyn ClientHost) {
        if !self.attacking {
            return;
        }
        self.attacking = false;
        if self.was_pathing {
            pathing::resume();
            self.was_pathing = false;
        }
        if self.swap_back.get() && self.swapped {
            inv::swap(host, self.previous_slot, false);
            self.swapped = false;
        }
    }

    fn should_shield_break(&self, host: &dyn ClientHost) -> bool {
        self.shield_mode.get() == ShieldMode::Break
            && self.targets.iter().any(|&t| utils::is_player(host, t) && mobs::is_blocking(host, t))
    }

    fn entity_check(&self, host: &dyn ClientHost, e: EntityRef) -> bool {
        let Some(me) = utils::me(host) else { return false };
        if e == me || Some(e) == host.camera_entity() || player::is_dead(host, e) {
            return false;
        }
        let Some([min, max]) = e.bounding_box(host) else { return false };
        let at = player::position(host);
        let near = std::array::from_fn(|i| at[i].max(min[i]).min(max[i]));
        if !player::within_point(host, near, self.range.get()) {
            return false;
        }
        let kind = utils::kind(host, e);
        if !self.entities.with(|v| v.contains(&kind)) {
            return false;
        }
        if self.ignore_named.get() && e.custom_name(host).ok().flatten().is_some() {
            return false;
        }
        if !player::can_see(host, e) && !player::within(host, e, self.walls_range.get()) {
            return false;
        }
        let kind = kind.strip_prefix("minecraft:").unwrap_or(&kind);
        if self.ignore_tamed.get() {
            let own = host.local_player().map(|p| p.uuid());
            if mobs::spawn(e.id()).and_then(|s| s.owner).is_some_and(|o| Some(o) == own) {
                return false;
            }
        }
        if self.ignore_passive.get() {
            if kind == "enderman" && !mobs::creepy(e) {
                return false;
            }
            if matches!(kind, "piglin" | "zombified_piglin" | "wolf") && !mobs::aggressive(e) {
                return false;
            }
        }
        if kind == "player" {
            if utils::game_mode(host, e) == Some(GameMode::Creative)
                || utils::is_friend(host, e)
                || (self.shield_mode.get() == ShieldMode::Ignore && mobs::is_blocking(host, e))
            {
                return false;
            }
        }
        match kind {
            "zombie" | "husk" | "drowned" | "zombie_villager" | "zombified_piglin" | "piglin" | "hoglin" | "zoglin" => {
                self.hostile_age.get().test(host, e)
            }
            _ if AGEABLE.contains(&kind) => self.passive_age.get().test(host, e),
            _ => true,
        }
    }

    fn delay_check(&mut self, host: &dyn ClientHost) -> bool {
        if SWITCH_TIMER.get() > 0 {
            SWITCH_TIMER.set(SWITCH_TIMER.get() - 1);
            return false;
        }
        let mut delay = if self.custom_delay.get() { self.hit_delay.get() as f32 } else { 0.5 };
        if self.tps_sync.get() {
            delay /= tick_rate::get() / 20.0;
        }
        if self.custom_delay.get() {
            if (self.hit_timer as f32) < delay {
                self.hit_timer += 1;
                return false;
            }
            return true;
        }
        host.local_attack_strength_scale(delay).unwrap_or(0.0) >= 1.0
    }

    fn attack(&mut self, host: &dyn ClientHost, target: EntityRef) {
        if self.rotation.get() == RotationMode::OnHit {
            rotate_to(host, target);
        }
        game::attack(target);
        game::attack_swing(false, SwingMode::Both);
        self.hit_timer = 0;
    }

    fn acceptable_weapon(&self, host: &dyn ClientHost, stack: Option<&ItemStack>) -> bool {
        let tag = |t: &str| inv::in_tag(host, stack, t);
        if self.should_shield_break(host) && tag("minecraft:axes") {
            return true;
        }
        if self.attack_when_holding.get() == AttackItems::All {
            return true;
        }
        self.weapons.with(|w| {
            let wants = |id: &str| w.iter().any(|x| x == id);
            (wants("minecraft:diamond_sword") && tag("minecraft:swords"))
                || (wants("minecraft:diamond_axe") && tag("minecraft:axes"))
                || (wants("minecraft:diamond_pickaxe") && tag("minecraft:pickaxes"))
                || (wants("minecraft:diamond_shovel") && tag("minecraft:shovels"))
                || (wants("minecraft:diamond_hoe") && tag("minecraft:hoes"))
                || (wants("minecraft:mace") && inv::is(host, stack, "minecraft:mace"))
                || (wants("minecraft:diamond_spear") && tag("minecraft:spears"))
                || (wants("minecraft:trident") && inv::is(host, stack, "minecraft:trident"))
        })
    }

    /// The conditions that make a tick do nothing but stop.
    fn paused(&self, host: &dyn ClientHost) -> bool {
        let Some(me) = utils::me(host) else { return true };
        player::is_dead(host, me)
            || utils::game_mode(host, me) == Some(GameMode::Spectator)
            || (self.pause_on_use.get() && (game::is_destroying() || player::is_using_item(host)))
            || (self.only_on_click.get() && !game::attack_key())
            || (self.pause_on_lag.get() && tick_rate::since_last() >= 1.0)
            || (self.pause_on_ca.get() && super::crystal_aura_places())
    }
}

/// `Rotations.rotate(getYaw(target), getPitch(target, Target.Body))`.
fn rotate_to(host: &dyn ClientHost, target: EntityRef) {
    if let Some((yaw, pitch)) = interact::angles_to_entity(host, target) {
        rotations::rotate(yaw, pitch, 0);
    }
}

impl Behaviour for KillAura {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.previous_slot = -1;
        self.swapped = false;
        SWITCH_DELAY.set(Some(self.switch_delay.get()));
    }

    fn on_deactivate(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        SWITCH_DELAY.set(None);
        self.set_targets(host, Vec::new());
        self.stop_attacking(host);
    }

    fn game_left(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.set_targets(host, Vec::new());
    }

    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        SWITCH_DELAY.set(Some(self.switch_delay.get()));
        if self.paused(host) {
            self.stop_attacking(host);
            return;
        }
        let targets = if self.only_on_look.get() {
            match host.crosshair_target() {
                Some(CrosshairTarget::Entity { entity, .. }) if self.entity_check(host, entity) => vec![entity],
                _ => {
                    self.stop_attacking(host);
                    return;
                }
            }
        } else {
            let good = |e: EntityRef| self.entity_check(host, e);
            player::targets(host, &good, self.priority.get(), self.max_targets.get().max(0) as usize)
        };
        self.set_targets(host, targets);
        let Some(&primary) = self.targets.first() else {
            self.stop_attacking(host);
            return;
        };
        if self.auto_switch.get() {
            // `new FindItemResult(selected, -1)` is found: it swaps to the slot already held.
            let mut slot = Some(inv::selected(host));
            if self.attack_when_holding.get() == AttackItems::Weapons {
                let found = inv::find_range(host, &|s| self.acceptable_weapon(host, s), 0, 8);
                slot = found.found().then_some(found.slot);
            }
            if self.should_shield_break(host) {
                let axe = inv::find_range(host, &|s| inv::in_tag(host, s, "minecraft:axes"), 0, 8);
                if axe.found() {
                    slot = Some(axe.slot);
                }
            }
            if let Some(slot) = slot {
                if !self.swapped {
                    self.previous_slot = inv::selected(host);
                    self.swapped = true;
                }
                inv::swap(host, slot, false);
            }
        }
        if !self.acceptable_weapon(host, inv::main_hand(host).as_ref()) {
            self.stop_attacking(host);
            return;
        }
        self.attacking = true;
        if self.rotation.get() == RotationMode::Always {
            rotate_to(host, primary);
        }
        if self.pause_on_combat.get() && !self.was_pathing && pathing::is_pathing(host) {
            pathing::pause();
            self.was_pathing = true;
        }
        if self.delay_check(host) {
            for target in self.targets.clone() {
                self.attack(host, target);
            }
        }
    }

    fn info_string(&self) -> Option<String> {
        self.name.clone()
    }
}
