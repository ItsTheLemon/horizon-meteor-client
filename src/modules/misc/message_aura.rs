//! `systems.modules.misc.MessageAura`
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, boolean, string};
use crate::utils;
use mod_api::ClientHost;

struct MessageAura {
    message: Setting<String>,
    ignore_friends: Setting<bool>,
}

pub fn register() {
    crate::modules::add(
        Info::new(
            Category::Misc,
            "message-aura",
            "Sends a specified message to any player that enters render distance.",
        ),
        |settings| {
            let sg = settings.default_group();
            MessageAura {
                message: sg.add(string("message", "The specified message sent to the player.", "Meteor on Crack!")),
                ignore_friends: sg.add(boolean(
                    "ignore-friends",
                    "Will not send any messages to people friended.",
                    false,
                )),
            }
        },
    );
}

impl Behaviour for MessageAura {
    fn entity_added(&mut self, _: &Module, host: &mut dyn ClientHost, id: u32) {
        let Some(player) = super::notifier::level_entity(host, id) else { return };
        if utils::kind(host, player) != "minecraft:player" || utils::player_entity(host) == Some(player) {
            return;
        }
        if !self.ignore_friends.get() || !utils::is_friend(host, player) {
            let name = player.name(host).unwrap_or_default();
            crate::chat::send_player_msg(host, &format!("/msg {name} {}", self.message.get()), true);
        }
    }
}
