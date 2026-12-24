//! `systems.modules.player.BreakDelay`, and the `BlockBreakingCooldownEvent` it answers.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, int};
use mod_api::ClientHost;
use std::cell::{Cell, OnceCell};

struct Config {
    cooldown: Setting<i32>,
    no_insta_break: Setting<bool>,
}

thread_local! {
    static CONFIG: OnceCell<Config> = const { OnceCell::new() };
    static BREAK_BLOCK_COOLDOWN: Cell<bool> = const { Cell::new(false) };
}

struct BreakDelay;

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "break-delay", "Changes the delay between breaking blocks."),
        |settings: &Settings| {
            let g = settings.default_group();
            let config = Config {
                cooldown: g.add(int("cooldown", "Block break cooldown in ticks.", 0).min(0).slider_max(5)),
                no_insta_break: g.add(boolean(
                    "no-insta-break",
                    "Prevents you from misbreaking blocks if you can instantly break them.",
                    false,
                )),
            };
            CONFIG.with(|c| c.set(config).ok());
            BreakDelay
        },
    );
}

fn config<R>(f: impl FnOnce(&Config) -> R) -> Option<R> {
    crate::modules::is_active("break-delay").then(|| CONFIG.with(|c| c.get().map(f))).flatten()
}

/// `BlockBreakingCooldownEvent`: the ticks to wait after a break instead of `vanilla`.
pub fn cooldown(vanilla: u32) -> u32 {
    config(|c| if BREAK_BLOCK_COOLDOWN.replace(false) { 5 } else { c.cooldown.get().max(0) as u32 }).unwrap_or(vanilla)
}

pub fn prevent_insta_break() -> bool {
    config(|c| c.no_insta_break.get()).unwrap_or(false)
}

impl Behaviour for BreakDelay {
    fn mouse_button(&mut self, _: &Module, _: &mut dyn ClientHost, _: &str, pressed: bool) {
        if pressed && prevent_insta_break() {
            BREAK_BLOCK_COOLDOWN.set(true);
        }
    }
}
