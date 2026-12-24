//! `systems.modules.player.FastUse`.
use crate::module::{Behaviour, Category, Info};
use crate::settings::{ListOf, Setting, Settings, boolean, int, list};
use std::cell::OnceCell;

crate::meteor_enum!(
    enum Mode { All => "All", Some => "Some" }
);

struct Config {
    mode: Setting<Mode>,
    items: Setting<Vec<String>>,
    blocks: Setting<bool>,
    cooldown: Setting<i32>,
}

thread_local! {
    static CONFIG: OnceCell<Config> = const { OnceCell::new() };
}

struct FastUse;
impl Behaviour for FastUse {}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "fast-use", "Allows you to use items at very high speeds."),
        |settings: &Settings| {
            let g = settings.default_group();
            let mode = g.add(Mode::setting("mode", "Which items to fast use.", Mode::All));
            let some = |mode: &Setting<Mode>| {
                let mode = mode.clone();
                move || mode.get() == Mode::Some
            };
            let config = Config {
                items: g.add(
                    list(ListOf::Item, "items", "Which items should fast place work on in \"Some\" mode.", &[])
                        .visible(some(&mode)),
                ),
                blocks: g.add(
                    boolean("blocks", "Fast-places blocks if the mode is \"Some\" mode.", false).visible(some(&mode)),
                ),
                cooldown: g.add(int("cooldown", "Fast-use cooldown in ticks.", 0).min(0).slider_max(4)),
                mode,
            };
            CONFIG.with(|c| c.set(config).ok());
            FastUse
        },
    );
}

/// `getItemUseCooldown` for the hand about to be used (air for an empty one), or None while off.
pub fn item_use_cooldown(item: &str, is_block: bool) -> Option<u32> {
    if !crate::modules::is_active("fast-use") {
        return None;
    }
    CONFIG.with(|c| {
        let c = c.get()?;
        let works =
            c.mode.get() == Mode::All || (c.blocks.get() && is_block) || c.items.with(|l| l.iter().any(|i| i == item));
        Some(if works { c.cooldown.get().max(0) as u32 } else { 4 })
    })
}
