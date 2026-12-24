// `StringUtil.trimChatMessage`: BetterChat's infinite-chat-box
fn meteor_chat_trim(value: String, message: &str) -> String {
    use mod_meteor_client::modules::misc::better_chat;
    if better_chat::infinite_chat_box() { better_chat::normalized(message) } else { value }
}
