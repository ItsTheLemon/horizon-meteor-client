//! `systems.modules.combat.AutoArmor`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, int, list};
use crate::{damage, inv, utils};
use mod_api::{ClientHost, ItemStack, Tag};

const BINDING: &str = "minecraft:binding_curse";
const BLAST: &str = "minecraft:blast_protection";

crate::meteor_enum! {
    pub enum Protection {
        Protection => "Protection",
        BlastProtection => "BlastProtection",
        FireProtection => "FireProtection",
        ProjectileProtection => "ProjectileProtection",
    }
}

impl Protection {
    fn enchantment(self) -> &'static str {
        match self {
            Self::Protection => "minecraft:protection",
            Self::BlastProtection => BLAST,
            Self::FireProtection => "minecraft:fire_protection",
            Self::ProjectileProtection => "minecraft:projectile_protection",
        }
    }
}

/// One armor slot, by its index (0 feet to 3 head).
struct ArmorPiece {
    slot: i32,
    best_slot: i32,
    best_score: i32,
    score: i32,
    durability: i32,
}

struct AutoArmor {
    preferred: Setting<Protection>,
    delay: Setting<i32>,
    avoided: Setting<Vec<String>>,
    blast_leggings: Setting<bool>,
    anti_break: Setting<bool>,
    ignore_elytra: Setting<bool>,
    /// Kept in the order of the last sort, as Java's array is.
    pieces: [ArmorPiece; 4],
    timer: i32,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Combat, "auto-armor", "Automatically equips armor."), AutoArmor::new);
}

fn is_armor(host: &dyn ClientHost, stack: &ItemStack) -> bool {
    ["foot", "leg", "chest", "head"].iter().any(|p| inv::in_tag(host, Some(stack), &format!("minecraft:{p}_armor")))
}

/// `getItemSlotId`: 0 feet, 1 legs, 2 chest, 3 head.
fn slot_index(host: &dyn ClientHost, stack: &ItemStack) -> i32 {
    if inv::component(host, stack, "minecraft:glider").is_some() {
        return 2;
    }
    let Some(Tag::Compound(equippable)) = inv::component(host, stack, "minecraft:equippable") else { return -1 };
    let slot = equippable.iter().find(|(k, _)| k.to_string_lossy() == "slot").map(|(_, v)| v.clone());
    let Some(Tag::String(slot)) = slot else { return -1 };
    ["feet", "legs", "chest", "head"].iter().position(|s| slot.to_string_lossy() == *s).map_or(-1, |i| i as i32)
}

/// `isDamageableItem()` with at most 10 durability left.
fn about_to_break(host: &dyn ClientHost, stack: &ItemStack) -> bool {
    inv::component(host, stack, "minecraft:unbreakable").is_none()
        && inv::durability_left(host, stack).is_some_and(|d| d <= 10)
}

impl AutoArmor {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        AutoArmor {
            preferred: g.add(Protection::setting(
                "preferred-protection",
                "Which type of protection to prefer.",
                Protection::Protection,
            )),
            delay: g.add(int("swap-delay", "The delay between equipping armor pieces.", 1).min(0).slider_max(5)),
            avoided: g.add(list(
                ListOf::Enchantment,
                "avoided-enchantments",
                "Enchantments that should be avoided.",
                &[BINDING, "minecraft:frost_walker"],
            )),
            blast_leggings: g.add(boolean(
                "blast-prot-leggings",
                "Uses blast protection for leggings regardless of preferred protection.",
                true,
            )),
            anti_break: g.add(boolean("anti-break", "Takes off armor if it is about to break.", false)),
            ignore_elytra: g.add(boolean(
                "ignore-elytra",
                "Will not replace your elytra if you have it equipped.",
                true,
            )),
            pieces: [3, 2, 1, 0].map(|slot| ArmorPiece { slot, best_slot: -1, best_score: -1, score: -1, durability: i32::MAX }),
            timer: 0,
        }
    }

    fn score(&self, host: &dyn ClientHost, stack: &ItemStack) -> i32 {
        let enchantments = inv::enchantments(stack);
        let level = |id: &str| enchantments.iter().find(|e| e.0 == id).map_or(0, |e| e.1 as i32);
        let mut protection = self.preferred.get().enchantment();
        if is_armor(host, stack) && self.blast_leggings.get() && slot_index(host, stack) == 1 {
            protection = BLAST;
        }
        let mut score = 3 * level(protection)
            + level("minecraft:protection")
            + level(BLAST)
            + level("minecraft:fire_protection")
            + level("minecraft:projectile_protection")
            + level("minecraft:unbreaking")
            + 2 * level("minecraft:mending");
        for modifier in damage::attribute_modifiers(host, stack) {
            if !matches!(modifier.attribute.as_str(), "minecraft:armor" | "minecraft:armor_toughness") {
                continue;
            }
            let e = modifier.amount;
            use mod_api::AttributeOperation as Op;
            score += match modifier.operation {
                Op::AddValue => e,
                Op::AddMultipliedBase => {
                    let me = utils::me(host).and_then(|me| host.living(me));
                    e * me.and_then(|l| l.attribute_base(host, &modifier.attribute)).unwrap_or(0.0)
                }
                Op::AddMultipliedTotal => e * f64::from(score),
                _ => 0.0,
            } as i32;
        }
        score
    }

    fn calculate(&self, host: &dyn ClientHost, i: usize) -> (i32, i32) {
        let piece = &self.pieces[i];
        if self.timer > 0 {
            return (piece.score, piece.durability);
        }
        let Some(stack) = inv::stack(host, 36 + piece.slot) else {
            return (0, piece.durability);
        };
        let keep = self.ignore_elytra.get() || crate::modules::is_active("chest-swap");
        // the highest score keeps a piece on
        if keep && inv::is(host, Some(&stack), "minecraft:elytra") {
            return (i32::MAX, piece.durability);
        }
        if inv::enchantment_level(Some(&stack), BINDING) > 0 {
            return (i32::MAX, piece.durability);
        }
        let mut score = self.score(host, &stack);
        for id in self.avoided.get() {
            score -= 2 * inv::enchantment_level(Some(&stack), &id) as i32;
        }
        if self.anti_break.get() && about_to_break(host, &stack) {
            score = -1;
        }
        (score, inv::durability_left(host, &stack).unwrap_or(0))
    }

    fn apply(&mut self, host: &mut dyn ClientHost, i: usize) {
        let piece = &self.pieces[i];
        if self.timer > 0 || piece.score == i32::MAX {
            return;
        }
        let armor = 36 + piece.slot;
        if piece.best_score > piece.score {
            inv::move_(host, piece.best_slot, armor);
            self.timer = self.delay.get();
        } else if self.anti_break.get() && piece.durability <= 10 {
            if let Some(empty) = (0..36).find(|&i| inv::stack(host, i).is_none()) {
                inv::move_(host, armor, empty);
                self.timer = self.delay.get();
            }
        }
    }
}

impl Behaviour for AutoArmor {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.timer = 0;
    }

    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if self.timer > 0 {
            self.timer -= 1;
            return;
        }
        for p in &mut self.pieces {
            (p.best_slot, p.best_score, p.score, p.durability) = (-1, -1, -1, i32::MAX);
        }
        let avoided = self.avoided.get();
        for i in 0..36 {
            let Some(stack) = inv::stack(host, i).filter(|s| is_armor(host, s)) else { continue };
            if self.anti_break.get() && about_to_break(host, &stack) {
                continue;
            }
            if inv::enchantments(&stack).iter().any(|e| avoided.contains(&e.0)) {
                continue;
            }
            let (score, slot) = (self.score(host, &stack), slot_index(host, &stack));
            if let Some(p) = self.pieces.iter_mut().find(|p| p.slot == slot) {
                if score > p.best_score {
                    (p.best_score, p.best_slot) = (score, i);
                }
            }
        }
        for i in 0..4 {
            (self.pieces[i].score, self.pieces[i].durability) = self.calculate(host, i);
        }
        let anti_break = self.anti_break.get();
        self.pieces.sort_by_key(|p| if anti_break && p.durability <= 10 { -1 } else { p.best_score });
        for i in 0..4 {
            self.apply(host, i);
        }
    }
}
