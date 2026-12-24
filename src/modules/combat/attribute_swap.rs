//! `systems.modules.combat.AttributeSwap`.
use super::hitboxes;
use crate::module::{Behaviour, Category, Info, Module};
use crate::modules::render::trajectories;
use crate::settings::{Setting, SettingGroup, Settings, boolean, int};
use crate::{damage, game, inv, mobs, player, utils};
use mod_api::{ClientHost, CrosshairTarget, EntityRef, EquipmentSlot, GameMode, ItemStack};

crate::meteor_enum! {
    pub enum Mode { Simple => "Simple", Smart => "Smart" }
}

struct AttributeSwap {
    mode: Setting<Mode>,
    target_slot: Setting<i32>,
    swap_on_miss: Setting<bool>,
    swap_back: Setting<bool>,
    swap_back_delay: Setting<i32>,
    shield_break: Setting<bool>,
    durability: Setting<bool>,
    sword_swapping: Setting<bool>,
    mace_swapping: Setting<bool>,
    spear_swapping: Setting<bool>,
    other_swapping: Setting<bool>,
    fire_aspect: Setting<bool>,
    looting: Setting<bool>,
    sharpness: Setting<bool>,
    smite: Setting<bool>,
    bane_of_arthropods: Setting<bool>,
    sweeping_edge: Setting<bool>,
    regular_mace: Setting<bool>,
    density: Setting<bool>,
    breach: Setting<bool>,
    wind_burst: Setting<bool>,
    impaling: Setting<bool>,
    lunge: Setting<bool>,
    spear_hitbox: Setting<bool>,
    exclude_lunge: Setting<bool>,
    only_on_weapon: Setting<bool>,
    /// The kinds of weapon that count, by item tag or by item.
    weapons: [(Setting<bool>, &'static str); 8],
    back_timer: i32,
    awaiting_back: bool,
}

/// What a stack is scored against.
#[derive(Clone, Copy, Default)]
struct Against {
    falling: bool,
    living: bool,
    player: bool,
    on_fire: bool,
    fire_resistant: bool,
    undead: bool,
    arthropod: bool,
    aquatic: bool,
    armor: f64,
    health: f32,
    fall_distance: f64,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "attribute-swap", "Swaps to a target slot when you attack."),
        AttributeSwap::new,
    );
}

fn level(stack: &ItemStack, enchantment: &str) -> f64 {
    f64::from(inv::enchantment_level(Some(stack), &format!("minecraft:{enchantment}")))
}

/// `AABB.clip(start, end).isPresent()`: whether the segment enters the box from outside.
fn enters([min, max]: [[f64; 3]; 2], start: [f64; 3], step: [f64; 3]) -> bool {
    let (mut near, mut far) = (f64::NEG_INFINITY, f64::INFINITY);
    for a in 0..3 {
        if step[a].abs() < 1.0e-7 {
            if start[a] < min[a] || start[a] > max[a] {
                return false;
            }
            continue;
        }
        let (t1, t2) = ((min[a] - start[a]) / step[a], (max[a] - start[a]) / step[a]);
        near = near.max(t1.min(t2));
        far = far.min(t1.max(t2));
    }
    near <= far && near > 0.0 && near < 1.0
}

impl AttributeSwap {
    fn new(settings: &Settings) -> Self {
        let general = settings.default_group();
        let swapping = settings.group("Swapping Options");
        let sword = settings.group("Sword Enchants");
        let maces = settings.group("Mace Enchants");
        let spears = settings.group("Spear Enchants");
        let other = settings.group("Other Enchants");
        let weapon = settings.group("Weapon Options");
        let mode = general.add(Mode::setting("mode", "The mode to use.", Mode::Simple));
        let is = |wanted: Mode| {
            let mode = mode.clone();
            move || mode.get() == wanted
        };
        let target_slot = general.add(
            int("target-slot", "Hotbar slot to swap to (1-9).", 1).range(1, 9).visible(is(Mode::Simple)),
        );
        let swap_on_miss = general.add(
            boolean(
                "swap-on-miss",
                "Whether to swap on a missed attack. Useful for quickly lunging with spears.",
                false,
            )
            .visible(is(Mode::Simple)),
        );
        let swap_back = general.add(boolean("swap-back", "Swap back to the original slot after a delay.", true));
        let on = swap_back.clone();
        let swap_back_delay = general.add(
            int("swap-back-delay", "Delay in ticks before swapping back.", 2)
                .min(0)
                .max(100)
                .slider(0, 20)
                .visible(move || on.get()),
        );
        let smart = |name, description| {
            swapping.add(boolean(name, description, true).visible(is(Mode::Smart)))
        };
        let shield_break =
            smart("shield-breaker", "Automatically swaps to an axe if the target is blocking.");
        let durability =
            smart("durability-saver", "Swaps to a non-damageable item to save durability on the main weapon.");
        let sword_swapping = smart("sword-swapping", "Enables smart swapping for sword enchantments.");
        let mace_swapping = smart("mace-swapping", "Enables smart swapping for mace enchantments.");
        let spear_swapping = smart("spear-swapping", "Enables smart swapping for spear enchantments.");
        let other_swapping =
            smart("other-swapping", "Enables smart swapping for other enchantments like Impaling.");
        let under = |group: &SettingGroup, parent: &Setting<bool>, name, description| {
            let (smart, parent) = (is(Mode::Smart), parent.clone());
            group.add(boolean(name, description, true).visible(move || smart() && parent.get()))
        };
        let s = &sword_swapping;
        let fire_aspect = under(
            &sword,
            s,
            "fire-aspect",
            "Swaps to an item with Fire Aspect to set the target on fire, if target isn't already on fire",
        );
        let looting = under(
            &sword,
            s,
            "looting",
            "Swaps to an item with Looting for better drops or more experience. Only prefers for mobs (but fire aspect is priority)",
        );
        let sharpness = under(
            &sword,
            s,
            "sharpness",
            "Swaps to an item with Sharpness for increased damage against all entities.",
        );
        let smite =
            under(&sword, s, "smite", "Swaps to an item with Smite for increased damage against undead mobs.");
        let bane_of_arthropods = under(
            &sword,
            s,
            "bane-of-arthropods",
            "Swaps to an item with Bane of Arthropods for increased damage against arthropods.",
        );
        let sweeping_edge = under(
            &sword,
            s,
            "sweeping-edge",
            "Swaps to an item with Sweeping Edge for increased sweeping attack damage.",
        );
        let m = &mace_swapping;
        let regular_mace = under(
            &maces,
            m,
            "regular-mace",
            "Swaps to a regular Mace when falling if no better option is available.",
        );
        let density =
            under(&maces, m, "density", "Swaps to a Mace with Density to deal increased damage when falling.");
        let breach =
            under(&maces, m, "breach", "Swaps to a Mace with Breach to reduce the target's armor effectiveness.");
        let wind_burst = under(
            &maces,
            m,
            "wind-burst",
            "Swaps to a Mace with Wind Burst to launch up when hitting while falling.",
        );
        let impaling = under(
            &other,
            &other_swapping,
            "impaling",
            "Swaps to an item with Impaling for increased damage against aquatic mobs.",
        );
        let lunge = under(&spears, &spear_swapping, "lunge", "Swaps to a spear with Lunge for traveling.");
        let spear_hitbox = under(
            &spears,
            &spear_swapping,
            "hitbox",
            "Swaps to a spear for extended reach when target is far.",
        );
        let (smart, a, b) = (is(Mode::Smart), spear_swapping.clone(), spear_hitbox.clone());
        let exclude_lunge = spears.add(
            boolean("exclude-lunge-from-hitbox", "Don't use lunge-enchanted spears for hitbox extension.", true)
                .visible(move || smart() && a.get() && b.get()),
        );
        let only_on_weapon = weapon
            .add(boolean("only-on-weapon", "Only swaps when holding a selected weapon in hand.", false));
        let weapons = [
            ("sword", "Works while holding a sword.", "#minecraft:swords"),
            ("axe", "Works while holding an axe.", "#minecraft:axes"),
            ("pickaxe", "Works while holding a pickaxe.", "#minecraft:pickaxes"),
            ("shovel", "Works while holding a shovel.", "#minecraft:shovels"),
            ("hoe", "Works while holding a hoe.", "#minecraft:hoes"),
            ("mace", "Works while holding a mace.", "minecraft:mace"),
            ("spear", "Works while holding a spear.", "#minecraft:spears"),
            ("trident", "Works while holding a trident.", "minecraft:trident"),
        ]
        .map(|(name, description, what)| {
            let on = only_on_weapon.clone();
            (weapon.add(boolean(name, description, true).visible(move || on.get())), what)
        });
        AttributeSwap {
            mode,
            target_slot,
            swap_on_miss,
            swap_back,
            swap_back_delay,
            shield_break,
            durability,
            sword_swapping,
            mace_swapping,
            spear_swapping,
            other_swapping,
            fire_aspect,
            looting,
            sharpness,
            smite,
            bane_of_arthropods,
            sweeping_edge,
            regular_mace,
            density,
            breach,
            wind_burst,
            impaling,
            lunge,
            spear_hitbox,
            exclude_lunge,
            only_on_weapon,
            weapons,
            back_timer: 0,
            awaiting_back: false,
        }
    }

    fn can_swap_by_weapon(&self, host: &dyn ClientHost) -> bool {
        let held = inv::main_hand(host);
        !self.only_on_weapon.get()
            || self.weapons.iter().any(|(on, what)| {
                on.get()
                    && match what.strip_prefix('#') {
                        Some(tag) => inv::in_tag(host, held.as_ref(), tag),
                        None => inv::is(host, held.as_ref(), what),
                    }
            })
    }

    fn perform_swap(&mut self, host: &dyn ClientHost, target: EntityRef) {
        if self.awaiting_back {
            return;
        }
        let slot = match self.mode.get() {
            Mode::Simple => self.target_slot.get() - 1,
            Mode::Smart => self.smart_slot(host, target),
        };
        self.do_swap(host, slot);
    }

    fn do_swap(&mut self, host: &dyn ClientHost, slot: i32) {
        if self.awaiting_back || !(0..=8).contains(&slot) || slot == inv::selected(host) {
            return;
        }
        if !inv::swap(host, slot, self.swap_back.get()) {
            return;
        }
        self.awaiting_back = self.swap_back.get();
        if self.awaiting_back {
            self.back_timer = self.swap_back_delay.get();
        }
    }

    fn smart_slot(&self, host: &dyn ClientHost, target: EntityRef) -> i32 {
        let axes = "minecraft:axes";
        let current = inv::main_hand(host);
        let living = mobs::is_living(host, target);
        if self.shield_break.get() && living && mobs::is_blocking(host, target) {
            if inv::in_tag(host, current.as_ref(), axes) {
                return -1;
            }
            let axe = inv::find_in_hotbar(host, &|s| inv::in_tag(host, s, axes)).slot;
            if axe != -1 {
                return axe;
            }
        }
        let kind = utils::kind(host, target);
        let sensitive = |to: &str| host.entity_type_in_tag(&kind, &format!("minecraft:sensitive_to_{to}"));
        let fall_distance = game::fall_distance();
        let against = Against {
            falling: fall_distance > 1.5 && !host.local_is_fall_flying(),
            living,
            player: utils::is_player(host, target),
            on_fire: target.is_on_fire(host).unwrap_or(false),
            fire_resistant: living
                && (damage::effect(host, target, "minecraft:fire_resistance").is_some()
                    || has_fire_protection(host, target)),
            undead: sensitive("smite"),
            arthropod: sensitive("bane_of_arthropods"),
            aquatic: sensitive("impaling"),
            armor: if living { damage::attribute(host, target, "minecraft:armor") } else { 0.0 },
            health: if living { mobs::health(host, target).unwrap_or(0.0) } else { 0.0 },
            fall_distance,
        };
        let stack = |i| inv::stack(host, i).filter(|s| s.count() > 0);
        let mut best = (self.score(host, current.as_ref().filter(|s| s.count() > 0), &against), -1);
        for i in 0..9 {
            if i == inv::selected(host) {
                continue;
            }
            let stack = stack(i);
            if stack.is_none() && !self.durability.get() {
                continue;
            }
            let score = self.score(host, stack.as_ref(), &against);
            if score > best.0 {
                best = (score, i);
            }
        }
        best.1
    }

    fn spear_slot(&self, host: &dyn ClientHost, need_lunge: bool) -> i32 {
        let selected = inv::selected(host);
        let valid = |i: &i32| {
            let Some(stack) = inv::stack(host, *i).filter(|s| inv::in_tag(host, Some(s), "minecraft:spears")) else {
                return false;
            };
            let has_lunge = level(&stack, "lunge") > 0.0;
            if need_lunge { has_lunge } else { !self.exclude_lunge.get() || !has_lunge }
        };
        std::iter::once(selected).chain(0..9).find(valid).unwrap_or(-1)
    }

    /// `getItemScore`.
    fn score(&self, host: &dyn ClientHost, stack: Option<&ItemStack>, to: &Against) -> f64 {
        let mut score = 0.0;
        if self.durability.get() {
            let damageable = |s: &ItemStack| {
                inv::durability_left(host, s).is_some() && inv::component(host, s, "minecraft:unbreakable").is_none()
            };
            score += match stack.filter(|s| damageable(s)) {
                None => 4.0,
                Some(s) => level(s, "unbreaking") * 0.05,
            };
        }
        let Some(stack) = stack else { return score };
        if self.sword_swapping.get() {
            let more = if to.on_fire { 1.5 } else { 1.0 };
            if self.fire_aspect.get() && !to.on_fire && !to.fire_resistant && level(stack, "fire_aspect") > 0.0 {
                score += 30.0;
            }
            if self.looting.get() && !to.player {
                let execute = (to.living && to.health < 20.0) || to.on_fire;
                score += level(stack, "looting") * if execute { 10.0 } else { 5.0 };
            }
            let sharpness = level(stack, "sharpness");
            if self.sharpness.get() && sharpness > 0.0 {
                score += (1.0 + 0.5 * (sharpness - 1.0)) * 3.0 * more;
            }
            if self.smite.get() && to.undead {
                score += level(stack, "smite") * 5.0 * more;
            }
            if self.bane_of_arthropods.get() && to.arthropod {
                score += level(stack, "bane_of_arthropods") * 5.0 * more;
            }
            if self.sweeping_edge.get() {
                score += level(stack, "sweeping_edge") * 3.0;
            }
        }
        if self.mace_swapping.get() {
            if self.breach.get() && to.living && to.armor > 0.0 {
                score += level(stack, "breach") * to.armor * 0.3;
            }
            let density = level(stack, "density");
            if self.density.get() && to.falling && density > 0.0 {
                score += 50.0 + density * to.fall_distance * 2.0;
            }
            if self.wind_burst.get() && to.falling {
                score += level(stack, "wind_burst") * 20.0;
            }
            if self.regular_mace.get() && to.falling && inv::is(host, Some(stack), "minecraft:mace") {
                score += 40.0;
            }
        }
        if self.other_swapping.get() && self.impaling.get() && to.aquatic {
            score += level(stack, "impaling") * 5.0;
        }
        score
    }
}

fn has_fire_protection(host: &dyn ClientHost, e: EntityRef) -> bool {
    [EquipmentSlot::Feet, EquipmentSlot::Legs, EquipmentSlot::Chest, EquipmentSlot::Head, EquipmentSlot::Body]
        .into_iter()
        .filter_map(|slot| mobs::equipment(host, e, slot))
        .any(|stack| level(&stack, "fire_protection") > 0.0)
}

/// `getTargetEntity`: whether a spear would reach something along the look.
fn spear_has_target(host: &dyn ClientHost) -> bool {
    let Some(me) = utils::me(host) else { return false };
    let Some([mut min, mut max]) = me.bounding_box(host) else { return false };
    let start = player::eye(host);
    let [yaw, pitch] = game::look().map(f32::to_radians);
    let look = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
    let step = look.map(|c| f64::from(c) * 7.0);
    for a in 0..3 {
        min[a] += step[a].min(0.0) - 1.0;
        max[a] += step[a].max(0.0) + 1.0;
    }
    utils::entities(host).into_iter().any(|e| {
        if e == me || utils::game_mode(host, e) == Some(GameMode::Spectator) || !trajectories::pickable(host, e) {
            return false;
        }
        let (Some([lo, hi]), Some(at)) = (e.bounding_box(host), e.position(host)) else { return false };
        // the entity's box, and the spear's own margin around it
        let margin = 0.150 + hitboxes::value(e.id());
        (0..3).all(|a| lo[a] < max[a] && hi[a] > min[a])
            && enters([lo.map(|c| c - margin), hi.map(|c| c + margin)], start, step)
            && utils::squared_distance(start, at) < 49.0
    })
}

impl Behaviour for AttributeSwap {
    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.back_timer = 0;
        self.awaiting_back = false;
    }

    fn do_attack(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        let hit = match host.crosshair_target() {
            Some(CrosshairTarget::Block { .. }) => return,
            Some(CrosshairTarget::Entity { entity, point, .. }) => Some((entity, point)),
            _ => None,
        };
        if !self.can_swap_by_weapon(host) {
            return;
        }
        let smart = self.mode.get() == Mode::Smart;
        if let Some((entity, point)) = hit {
            let near = || {
                let range = damage::attribute(host, utils::me(host)?, "minecraft:entity_interaction_range");
                Some(utils::squared_distance(point, player::eye(host)) <= range * range)
            };
            if if smart { near() == Some(true) } else { !self.swap_on_miss.get() } {
                self.perform_swap(host, entity);
                return;
            }
        }
        if smart && self.spear_swapping.get() {
            if self.spear_hitbox.get() && (hit.is_some() || spear_has_target(host)) {
                let slot = self.spear_slot(host, false);
                self.do_swap(host, slot);
                return;
            }
            if self.lunge.get() {
                let slot = self.spear_slot(host, true);
                if slot != -1 {
                    self.do_swap(host, slot);
                    return;
                }
            }
        }
        if !smart && self.swap_on_miss.get() {
            self.do_swap(host, self.target_slot.get() - 1);
        }
    }

    fn attack_entity(&mut self, _m: &Module, host: &mut dyn ClientHost, id: u32) -> bool {
        if self.can_swap_by_weapon(host)
            && !(self.mode.get() == Mode::Simple && self.swap_on_miss.get())
            && let Some(target) = utils::entities(host).into_iter().find(|e| e.id() == id)
        {
            self.perform_swap(host, target);
        }
        false
    }

    fn tick_post(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        if !self.awaiting_back {
            return;
        }
        self.back_timer -= 1;
        if self.back_timer >= 0 {
            return;
        }
        inv::swap_back(host);
        self.awaiting_back = false;
    }
}
