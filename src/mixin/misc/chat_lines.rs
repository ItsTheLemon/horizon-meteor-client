// BetterChat's longer chat history, also when the lines are laid out again.
fn meteor_chat_lines(chat: &mut Chat) {
    if let Some(want) = mod_meteor_client::modules::misc::better_chat::capacity(chat.history_capacity) {
        chat.history_capacity = want;
        let size = chat.history_capacity();
        chat.lines.truncate(size);
    }
}
