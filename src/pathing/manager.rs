//! `BaritonePathManager`.
use crate::starscript::ValueMap;
use baritone::api;
use baritone::java::api::behavior::i_pathing_behavior::IPathingBehavior as _;
use baritone::java::api::event::events::chat_event::ChatEvent;
use baritone::java::api::event::events::r#type::i_cancellable::ICancellable as _;
use baritone::java::api::event::listener::i_game_event_listener::IGameEventListener as _;
use mod_api::ClientHost;

/// `BaritoneUtils.IS_AVAILABLE`.
pub const AVAILABLE: bool = true;

/// `BaritoneUtils.getPrefix()`.
pub fn prefix() -> String {
    api::settings().prefix.value()
}

pub use api::{get_target_yaw as target_yaw, is_pathing, mine, move_in_direction, move_to, pause, resume, set_freecam, stop};

/// `follow(entity -> name.equalsIgnoreCase(..))`.
pub fn follow_player(host: &dyn ClientHost, name: &str) {
    let name = name.to_lowercase();
    api::follow(host, move |e| e.name.to_lowercase() == name);
}
/// `follow(X.class::isInstance)`.
pub fn follow_kind(host: &dyn ClientHost, kind: &'static str) {
    api::follow(host, move |e| e.kind == kind);
}

/// Baritone's own `sendChat` mixin, for messages this mod sends itself: true when it took the message.
pub fn send_chat(host: &dyn ClientHost, message: &str) -> bool {
    api::with(host, |b| {
        let mut chat = ChatEvent::new(message.to_owned());
        b.get_game_event_handler().borrow().on_send_chat_message(&mut chat);
        chat.is_cancelled()
    })
}

/// `getWorldScanner().scanChunkRadius(playerContext, blocks, 64, 10, 32)`.
pub fn scan(host: &dyn ClientHost, blocks: &[&str]) -> Vec<[i32; 3]> {
    api::scan_chunk_radius(host, blocks, 64, 10, 32)
}

/// `MeteorStarscript`'s `baritone` map.
pub fn starscript(ss: &ValueMap) {
    let map = ValueMap::default();
    map.supply("is_pathing", |h| api::with(h, |b| b.get_pathing_behavior().borrow().is_pathing()).into());
    map.supply("distance_to_goal", |h| api::distance_to_goal(h).unwrap_or(0.0).into());
    map.supply("process", |h| api::most_recent_in_control(h).map_or(String::new(), |(_, name)| name).into());
    map.supply("process_name", |h| api::most_recent_in_control(h).map_or(String::new(), |(class, _)| process_name(&class)).into());
    map.supply("eta", |h| api::estimated_ticks_to_goal(h).map_or(0.0, |t| t / 20.0).into());
    map.supply("prefix", |_| prefix().into());
    ss.set("baritone", map);
}

/// `baritoneProcessName`: the class without `Process`, its words apart.
fn process_name(class: &str) -> String {
    let class = class.strip_suffix("Process").unwrap_or(class);
    let mut name = String::new();
    for (i, c) in class.chars().enumerate() {
        if i > 0 && c.is_uppercase() {
            name.push(' ');
        }
        name.push(c);
    }
    name
}
