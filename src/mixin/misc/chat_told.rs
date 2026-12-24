// `ChatListener.showMessageToPlayer`'s sender
fn meteor_chat_told(system: bool, sender: u128) {
    mod_meteor_client::modules::misc::better_chat::told(if system { 0 } else { sender });
}
