// `GuiMessage.Line`'s sender
fn meteor_chat_lines_added(value: usize, chat: &Chat) -> usize {
    if value > 0
        && let Some(line) = chat.lines.front()
    {
        mod_meteor_client::modules::misc::better_chat::lines_added(line.message.as_ptr() as usize);
    }
    value
}
