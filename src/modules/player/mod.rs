//! `systems.modules.player`, registered in the order of `Modules.initPlayer()`.
pub mod auras;
pub mod air_place;
pub mod anti_afk;
pub mod anti_hunger;
pub mod exp_thrower;
pub mod fake_player;
pub mod ghost_hand;
pub mod instant_rebreak;
pub mod middle_click_extra;
pub mod auto_clicker;
pub mod auto_eat;
pub mod auto_fish;
pub mod auto_gap;
pub mod auto_mend;
pub mod auto_replenish;
pub mod auto_respawn;
pub mod auto_tool;
pub mod break_delay;
pub mod chest_swap;
pub mod fast_use;
pub mod liquid_interact;
pub mod multitask;
pub mod name_protect;
pub mod no_interact;
pub mod no_mining_trace;
pub mod no_rotate;
pub mod no_status_effects;
pub mod portals;
pub mod potion_saver;
pub mod reach;
pub mod rotation;
pub mod speed_mine;

pub fn register() {
    air_place::register();
    anti_afk::register();
    anti_hunger::register();
    auto_eat::register();
    auto_clicker::register();
    auto_fish::register();
    auto_gap::register();
    auto_mend::register();
    auto_replenish::register();
    auto_respawn::register();
    auto_tool::register();
    break_delay::register();
    chest_swap::register();
    exp_thrower::register();
    fake_player::register();
    fast_use::register();
    ghost_hand::register();
    instant_rebreak::register();
    liquid_interact::register();
    middle_click_extra::register();
    multitask::register();
    name_protect::register();
    no_interact::register();
    no_mining_trace::register();
    no_rotate::register();
    no_status_effects::register();
    portals::register();
    potion_saver::register();
    reach::register();
    rotation::register();
    speed_mine::register();
}

/// Effect ids with or without `minecraft:` (the game's own have none).
fn same_effect(a: &str, b: &str) -> bool {
    a.strip_prefix("minecraft:").unwrap_or(a) == b.strip_prefix("minecraft:").unwrap_or(b)
}
