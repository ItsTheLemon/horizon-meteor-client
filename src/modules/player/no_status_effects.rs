//! `systems.modules.player.NoStatusEffects`.
use crate::module::{Behaviour, Category, Info};
use crate::settings::{ListOf, Setting, Settings, list};
use std::cell::OnceCell;

thread_local! {
    static BLOCKED: OnceCell<Setting<Vec<String>>> = const { OnceCell::new() };
}

struct NoStatusEffects;
impl Behaviour for NoStatusEffects {}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "no-status-effects", "Blocks specified status effects."),
        |settings: &Settings| {
            let g = settings.default_group();
            let blocked = g.add(list(
                ListOf::StatusEffect,
                "blocked-effects",
                "Effects to block.",
                &["minecraft:levitation", "minecraft:jump_boost", "minecraft:slow_falling", "minecraft:dolphins_grace"],
            ));
            BLOCKED.with(|b| b.set(blocked).ok());
            NoStatusEffects
        },
    );
}

pub fn active() -> bool {
    crate::modules::is_active("no-status-effects")
}

/// `shouldBlock`: `hasEffect` answers no for it (`LivingEntityMixin`).
pub fn should_block(id: &str) -> bool {
    active() && BLOCKED.with(|b| b.get().is_some_and(|b| b.with(|l| l.iter().any(|e| super::same_effect(e, id)))))
}
