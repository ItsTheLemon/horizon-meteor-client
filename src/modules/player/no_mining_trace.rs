//! `systems.modules.player.NoMiningTrace`.
use crate::module::{Behaviour, Category, Info};
use crate::settings::{ListOf, Setting, Settings, boolean, list};
use std::cell::OnceCell;

struct Config {
    entities: Setting<Vec<String>>,
    only_when_holding_pickaxe: Setting<bool>,
}

thread_local! {
    static CONFIG: OnceCell<Config> = const { OnceCell::new() };
}

struct NoMiningTrace;
impl Behaviour for NoMiningTrace {}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "no-mining-trace", "Allows you to mine blocks through entities."),
        |settings: &Settings| {
            let g = settings.default_group();
            let config = Config {
                entities: g.add(list(
                    ListOf::EntityType,
                    "blacklisted-entities",
                    "Entities you will interact with as normal.",
                    &[],
                )),
                only_when_holding_pickaxe: g.add(boolean(
                    "only-when-holding-a-pickaxe",
                    "Whether or not to work only when holding a pickaxe.",
                    true,
                )),
            };
            CONFIG.with(|c| c.set(config).ok());
            NoMiningTrace
        },
    );
}

/// `canWork(entity)`: `pickaxe` is whether either hand holds one, `kind` the entity's type.
pub fn can_work(pickaxe: impl FnOnce() -> bool, kind: impl FnOnce() -> String) -> bool {
    crate::modules::is_active("no-mining-trace")
        && CONFIG.with(|c| {
            c.get().is_some_and(|c| {
                (!c.only_when_holding_pickaxe.get() || pickaxe()) && {
                    let kind = kind();
                    c.entities.with(|l| !l.contains(&kind))
                }
            })
        })
}
