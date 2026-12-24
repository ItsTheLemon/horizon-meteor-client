//! Misc modules: one file per module, registered here.
pub mod anti_packet_kick;
pub mod auto_reconnect;
pub mod better_beacons;
pub mod better_chat;
pub mod inventory_tweaks;
mod book_bot;
pub mod discord_presence;
mod discord_ipc;
mod message_aura;
pub mod notebot;
pub mod notebot_song;
mod notifier;
pub mod sound_blocker;
pub mod packet_canceller;
pub mod packet_logger;
pub mod server_spoof;
mod spam;
pub mod swarm;

pub fn register() {
    anti_packet_kick::register();
    auto_reconnect::register();
    better_beacons::register();
    better_chat::register();
    book_bot::register();
    discord_presence::register();
    inventory_tweaks::register();
    message_aura::register();
    notebot::register();
    notifier::register();
    packet_canceller::register();
    packet_logger::register();
    server_spoof::register();
    sound_blocker::register();
    spam::register();
    swarm::register();
}
