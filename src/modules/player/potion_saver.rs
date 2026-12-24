//! `systems.modules.player.PotionSaver`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, list};
use mod_api::ClientHost;
use std::cell::{Cell, OnceCell};

struct Config {
    effects: Setting<Vec<String>>,
    only_when_stationary: Setting<bool>,
}

thread_local! {
    static CONFIG: OnceCell<Config> = const { OnceCell::new() };
    /// The input of the tick before: effects tick before the player moves.
    static MOVING: Cell<bool> = const { Cell::new(false) };
}

struct PotionSaver;

impl Behaviour for PotionSaver {
    fn tick_pre(&mut self, _: &Module, _: &mut dyn ClientHost) {
        MOVING.set(crate::player_ops::moving());
    }
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "potion-saver", "Stops potion effects ticking when you stand still."),
        |settings: &Settings| {
            let g = settings.default_group();
            let config = Config {
                effects: g.add(list(
                    ListOf::StatusEffect,
                    "effects",
                    "The effects to preserve.",
                    &[
                        "minecraft:strength",
                        "minecraft:absorption",
                        "minecraft:resistance",
                        "minecraft:fire_resistance",
                        "minecraft:speed",
                        "minecraft:haste",
                        "minecraft:regeneration",
                        "minecraft:water_breathing",
                        "minecraft:saturation",
                        "minecraft:luck",
                        "minecraft:slow_falling",
                        "minecraft:dolphins_grace",
                        "minecraft:conduit_power",
                        "minecraft:hero_of_the_village",
                    ],
                )),
                only_when_stationary: g.add(boolean(
                    "only-when-stationary",
                    "Only freezes effects when you aren't moving.",
                    false,
                )),
            };
            CONFIG.with(|c| c.set(config).ok());
            PotionSaver
        },
    );
}

/// `MobEffectInstanceMixin`: whether these effects count down this tick at all.
pub fn freezing_now() -> bool {
    crate::modules::is_active("potion-saver")
        && CONFIG.with(|c| c.get().is_some_and(|c| !c.only_when_stationary.get() || !MOVING.get()))
}

/// The game's effect ids carry no `minecraft:`.
pub fn preserves(id: &str) -> bool {
    CONFIG.with(|c| c.get().is_some_and(|c| c.effects.with(|l| l.iter().any(|e| super::same_effect(e, id)))))
}
