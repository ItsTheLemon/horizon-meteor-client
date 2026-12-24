//! `systems.modules.player.SpeedMine`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, double, int, list};
use crate::{interact, player_ops};
use mod_api::ClientHost;
use std::cell::OnceCell;

crate::meteor_enum!(
    pub enum Mode { Normal => "Normal", Haste => "Haste", Damage => "Damage" }
);
crate::meteor_enum!(
    enum ListMode { Whitelist => "Whitelist", Blacklist => "Blacklist" }
);

#[derive(Clone)]
struct SpeedMine {
    mode: Setting<Mode>,
    blocks: Setting<Vec<String>>,
    blocks_filter: Setting<ListMode>,
    modifier: Setting<f64>,
    haste_amplifier: Setting<i32>,
    instamine: Setting<bool>,
    grim_bypass: Setting<bool>,
}

thread_local! {
    static CONFIG: OnceCell<SpeedMine> = const { OnceCell::new() };
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "speed-mine", "Allows you to quickly mine blocks."),
        SpeedMine::new,
    );
}

fn remove_haste() {
    player_ops::soon(|| {
        if player_ops::effect("minecraft:haste").is_some_and(|(_, _, icon)| !icon) {
            player_ops::remove_effect("minecraft:haste");
        }
    });
}

impl SpeedMine {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let mode = g.add(Mode::setting("mode", "", Mode::Damage).on_changed(|_| remove_haste()));
        let shown = |good: fn(Mode) -> bool| {
            let mode = mode.clone();
            move || good(mode.get())
        };
        let blocks = g.add(
            list(ListOf::Block, "blocks", "Selected blocks.", &[]).visible(shown(|m| m != Mode::Haste)),
        );
        let blocks_filter = g.add(
            ListMode::setting("blocks-filter", "How to use the blocks setting.", ListMode::Blacklist)
                .visible(shown(|m| m != Mode::Haste)),
        );
        let modifier = g.add(
            double(
                "modifier",
                "Mining speed modifier. An additional value of 0.2 is equivalent to one haste level (1.2 = haste 1).",
                1.4,
            )
            .visible(shown(|m| m == Mode::Normal))
            .min(0),
        );
        let haste_amplifier = g.add(
            int("haste-amplifier", "What value of haste to give you. Above 2 not recommended.", 2)
                .min(1)
                .visible(shown(|m| m == Mode::Haste))
                .on_changed(|_| remove_haste()),
        );
        let instamine = g.add(
            boolean("instamine", "Whether or not to instantly mine blocks under certain conditions.", true)
                .visible(shown(|m| m == Mode::Damage)),
        );
        let grim_bypass = g.add(
            boolean("grim-bypass", "Bypasses Grim's fastbreak check, working as of 2.3.58", false)
                .visible(shown(|m| m == Mode::Damage)),
        );
        let module = SpeedMine { mode, blocks, blocks_filter, modifier, haste_amplifier, instamine, grim_bypass };
        CONFIG.with(|c| c.set(module.clone()).ok());
        module
    }

    fn filter(&self, block: &str) -> bool {
        let listed = self.blocks.with(|l| l.iter().any(|b| b == block));
        (self.blocks_filter.get() == ListMode::Whitelist) == listed
    }
}

fn config<R>(f: impl FnOnce(&SpeedMine) -> R) -> Option<R> {
    crate::modules::is_active("speed-mine").then(|| CONFIG.with(|c| c.get().map(f))).flatten()
}

/// `instamine() && filter(block)`.
pub fn instamine(block: &str) -> bool {
    config(|c| c.mode.get() == Mode::Damage && c.instamine.get() && c.filter(block)).unwrap_or(false)
}

/// The factor on `getDestroySpeed` in normal mode, for a block the list lets through.
pub fn modifier(block: &str) -> Option<f64> {
    config(|c| (c.mode.get() == Mode::Normal && c.filter(block)).then(|| c.modifier.get())).flatten()
}

/// Whether each `STOP_DESTROY_BLOCK` has an abort of the block above sent before it.
pub fn grim_bypass() -> bool {
    config(|c| c.mode.get() == Mode::Damage && c.grim_bypass.get()).unwrap_or(false)
}

impl Behaviour for SpeedMine {
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        remove_haste();
    }

    fn tick_pre(&mut self, _: &Module, _: &mut dyn ClientHost) {
        match self.mode.get() {
            Mode::Haste => {
                let amplifier = self.haste_amplifier.get() - 1;
                if player_ops::effect("minecraft:haste").is_none_or(|(_, has, _)| has <= amplifier) {
                    player_ops::add_effect("minecraft:haste", -1, amplifier);
                }
            }
            Mode::Damage => {
                let Some((pos, progress)) = interact::break_state().own else { return };
                if progress > 0.0 && progress + interact::destroy_progress(pos) >= 0.7 {
                    player_ops::set_destroy_progress(1.0);
                }
            }
            Mode::Normal => {}
        }
    }
}
