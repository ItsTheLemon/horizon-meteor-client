//! world modules: one file per module, registered here in Java's `initWorld` order.
pub mod ambience;
mod auto_breed;
mod auto_brewer;
mod auto_mount;
mod auto_nametag;
mod auto_shearer;
pub mod auto_sign;
mod auto_smelter;
pub mod build_height;
pub mod collisions;
mod enderman_look;
mod echest_farmer;
#[cfg(feature = "baritone")]
mod excavator;
mod flamethrower;
mod highway_builder;
#[cfg(feature = "baritone")]
mod infinity_miner;
mod liquid_filler;
pub mod no_ghost_blocks;
mod nuker;
mod packet_mine;
mod spawn_proofer;
mod stash_finder;
pub mod timer;
pub(crate) mod vein_miner;

pub fn register() {
    ambience::register();
    auto_breed::register();
    auto_brewer::register();
    auto_mount::register();
    auto_nametag::register();
    auto_shearer::register();
    auto_sign::register();
    auto_smelter::register();
    build_height::register();
    collisions::register();
    enderman_look::register();
    echest_farmer::register();
    #[cfg(feature = "baritone")]
    excavator::register();
    flamethrower::register();
    highway_builder::register();
    #[cfg(feature = "baritone")]
    infinity_miner::register();
    liquid_filler::register();
    no_ghost_blocks::register();
    nuker::register();
    packet_mine::register();
    stash_finder::register();
    spawn_proofer::register();
    timer::register();
    vein_miner::register();
}
