//! `systems.modules.player.Multitask`; `MinecraftMixin`'s half is in `src/mixin/player/multitask_*.rs`.
use crate::module::{Behaviour, Category, Info};
use crate::settings::{Setting, Settings, boolean};
use std::cell::{Cell, OnceCell};

thread_local! {
    static ATTACKING_ENTITIES: OnceCell<Setting<bool>> = const { OnceCell::new() };
    static FIRST_CHECK: Cell<bool> = const { Cell::new(false) };
}

struct Multitask;
impl Behaviour for Multitask {}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "multitask", "Lets you use items and attack at the same time."),
        |settings: &Settings| {
            let g = settings.default_group();
            let on = g.add(boolean("attacking-entities", "Lets you attack entities while using an item.", true));
            ATTACKING_ENTITIES.with(|a| a.set(on).ok());
            Multitask
        },
    );
}

pub fn active() -> bool {
    crate::modules::is_active("multitask")
}

pub fn attacking_entities() -> bool {
    active() && ATTACKING_ENTITIES.with(|a| a.get().is_some_and(Setting::get))
}

/// `handleKeybinds` asks `isUsingItem()` twice; only the first answer is changed.
pub fn before_first_check() {
    FIRST_CHECK.set(attacking_entities());
}

pub fn first_check() -> bool {
    FIRST_CHECK.replace(false)
}
