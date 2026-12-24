//! `systems.modules.world.AutoBrewer`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings};
use crate::{interact, inv};
use mod_api::{ClientHost, ItemStack, MenuRef, Tag};

crate::meteor_enum!(
    enum MyPotion {
        Swiftness => "Swiftness", SwiftnessLong => "SwiftnessLong", SwiftnessStrong => "SwiftnessStrong",
        Slowness => "Slowness", SlownessLong => "SlownessLong", SlownessStrong => "SlownessStrong",
        JumpBoost => "JumpBoost", JumpBoostLong => "JumpBoostLong", JumpBoostStrong => "JumpBoostStrong",
        Strength => "Strength", StrengthLong => "StrengthLong", StrengthStrong => "StrengthStrong",
        Healing => "Healing", HealingStrong => "HealingStrong", Harming => "Harming", HarmingStrong => "HarmingStrong",
        Poison => "Poison", PoisonLong => "PoisonLong", PoisonStrong => "PoisonStrong",
        Regeneration => "Regeneration", RegenerationLong => "RegenerationLong", RegenerationStrong => "RegenerationStrong",
        FireResistance => "FireResistance", FireResistanceLong => "FireResistanceLong",
        WaterBreathing => "WaterBreathing", WaterBreathingLong => "WaterBreathingLong",
        NightVision => "NightVision", NightVisionLong => "NightVisionLong",
        Invisibility => "Invisibility", InvisibilityLong => "InvisibilityLong",
        TurtleMaster => "TurtleMaster", TurtleMasterLong => "TurtleMasterLong", TurtleMasterStrong => "TurtleMasterStrong",
        SlowFalling => "SlowFalling", SlowFallingLong => "SlowFallingLong",
        Weakness => "Weakness", WeaknessLong => "WeaknessLong"
    }
);

impl MyPotion {
    fn ingredients(self) -> Vec<&'static str> {
        use MyPotion::*;
        const WART: &str = "nether_wart";
        const RED: &str = "redstone";
        const GLOW: &str = "glowstone_dust";
        const SPIDER: &str = "fermented_spider_eye";
        const MELON: &str = "glistering_melon_slice";
        match self {
            Swiftness => vec![WART, "sugar"],
            SwiftnessLong => vec![WART, "sugar", RED],
            SwiftnessStrong => vec![WART, "sugar", GLOW],
            Slowness => vec![WART, "sugar", SPIDER],
            SlownessLong => vec![WART, "sugar", SPIDER, RED],
            SlownessStrong => vec![WART, "sugar", SPIDER, GLOW],
            JumpBoost => vec![WART, "rabbit_foot"],
            JumpBoostLong => vec![WART, "rabbit_foot", RED],
            JumpBoostStrong => vec![WART, "rabbit_foot", GLOW],
            Strength => vec![WART, "blaze_powder"],
            StrengthLong => vec![WART, "blaze_powder", RED],
            StrengthStrong => vec![WART, "blaze_powder", GLOW],
            Healing => vec![WART, MELON],
            HealingStrong => vec![WART, MELON, GLOW],
            Harming => vec![WART, MELON, SPIDER],
            HarmingStrong => vec![WART, MELON, SPIDER, GLOW],
            Poison => vec![WART, "spider_eye"],
            PoisonLong => vec![WART, "spider_eye", RED],
            PoisonStrong => vec![WART, "spider_eye", GLOW],
            Regeneration => vec![WART, "ghast_tear"],
            RegenerationLong => vec![WART, "ghast_tear", RED],
            RegenerationStrong => vec![WART, "ghast_tear", GLOW],
            FireResistance => vec![WART, "magma_cream"],
            FireResistanceLong => vec![WART, "magma_cream", RED],
            WaterBreathing => vec![WART, "pufferfish"],
            WaterBreathingLong => vec![WART, "pufferfish", RED],
            NightVision => vec![WART, "golden_carrot"],
            NightVisionLong => vec![WART, "golden_carrot", RED],
            Invisibility => vec![WART, "golden_carrot", SPIDER],
            InvisibilityLong => vec![WART, "golden_carrot", SPIDER, RED],
            TurtleMaster => vec![WART, "turtle_helmet"],
            TurtleMasterLong => vec![WART, "turtle_helmet", RED],
            TurtleMasterStrong => vec![WART, "turtle_helmet", GLOW],
            SlowFalling => vec![WART, "phantom_membrane"],
            SlowFallingLong => vec![WART, "phantom_membrane", RED],
            Weakness => vec![SPIDER],
            WeaknessLong => vec![SPIDER, RED],
        }
    }
}

struct AutoBrewer {
    potion: Setting<MyPotion>,
    ingredient: i32,
    first: bool,
    timer: i32,
}

pub fn register() {
    crate::modules::add(Info::new(Category::World, "auto-brewer", "Automatically brews the specified potion."), AutoBrewer::new);
}

fn slot(host: &dyn ClientHost, menu: MenuRef, index: usize) -> Option<ItemStack> {
    menu.slot(host, index).flatten()
}

fn is_water(stack: &ItemStack) -> bool {
    let Some(components) = stack.components() else { return false };
    let field = |c: &mod_api::Compound, name: &str| c.iter().find(|(k, _)| k.to_string_lossy() == name).map(|(_, v)| v.clone());
    let water = |t: &Tag| matches!(t, Tag::String(s) if s.to_string_lossy() == "minecraft:water");
    match field(components.as_nbt(), "minecraft:potion_contents") {
        Some(Tag::Compound(c)) => field(&c, "potion").is_some_and(|t| water(&t)),
        Some(t) => water(&t),
        None => false,
    }
}

impl AutoBrewer {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        AutoBrewer {
            potion: g.add(MyPotion::setting("potion", "The type of potion to brew.", MyPotion::Strength)),
            ingredient: 0,
            first: false,
            timer: 0,
        }
    }

    /// The first of the player's slots in the stand's menu holding the item.
    fn find(&self, host: &dyn ClientHost, menu: MenuRef, good: &dyn Fn(&ItemStack) -> bool) -> Option<usize> {
        let count = menu.slot_count(host)?;
        (5..count).find(|&i| slot(host, menu, i).is_some_and(|s| good(&s)))
    }

    fn give_up(&self, m: &Module, host: &mut dyn ClientHost, message: &str) {
        m.error(host, message);
        m.queue_toggle();
    }

    /// True stops this tick's step.
    fn step(&mut self, m: &Module, host: &mut dyn ClientHost, menu: MenuRef, fuel: i32) -> bool {
        let ingredients = self.potion.get().ingredients();
        if self.ingredient == -2 {
            for i in 0..3 {
                inv::shift_click_id(host, i);
                if slot(host, menu, i).is_some() {
                    self.give_up(m, host, "You do not have a sufficient amount of inventory space... disabling.");
                    return true;
                }
            }
        } else if self.ingredient == -1 {
            let potion = inv::key(host, "minecraft:potion");
            for i in 0..3 {
                let Some(from) = self.find(host, menu, &|s| Some(s.item()) == potion && is_water(s)) else {
                    self.give_up(m, host, "You do not have a sufficient amount of water bottles to complete this brew... disabling.");
                    return true;
                };
                inv::move_ids(host, from, i);
            }
        } else if (self.ingredient as usize) < ingredients.len() {
            if fuel == 0 {
                let powder = inv::key(host, "minecraft:blaze_powder");
                let Some(from) = self.find(host, menu, &|s| Some(s.item()) == powder) else {
                    self.give_up(m, host, "You do not have a sufficient amount of blaze powder to use as fuel for the brew... disabling.");
                    return true;
                };
                inv::move_ids(host, from, 4);
            }
            let name = ingredients[self.ingredient as usize];
            let item = inv::key(host, &format!("minecraft:{name}"));
            let Some(from) = self.find(host, menu, &|s| Some(s.item()) == item) else {
                let shown = host.translate(&format!("item.minecraft.{name}")).unwrap_or_else(|| name.to_owned());
                self.give_up(m, host, &format!("You do not have any {shown} left in your inventory... disabling."));
                return true;
            };
            inv::move_ids(host, from, 3);
        } else {
            self.ingredient = -2;
            self.timer = 0;
            return false;
        }
        self.ingredient += 1;
        self.timer = 0;
        false
    }
}

impl Behaviour for AutoBrewer {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.first = false;
    }

    /// `BrewingStandScreen`'s `containerTick`.
    fn tick_post(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let menu = inv::menu(host).filter(|menu| menu.kind(host).flatten().as_deref() == Some("minecraft:brewing_stand"));
        let Some(menu) = menu else {
            self.first = false;
            return;
        };
        self.timer += 1;
        if !self.first {
            self.first = true;
            self.ingredient = -2;
            self.timer = 0;
        }
        let Some([brew_time, fuel, ..]) = interact::menu_data() else { return };
        if brew_time != 0 || self.timer < 5 {
            return;
        }
        self.step(m, host, menu, fuel);
    }
}
