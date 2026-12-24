// `ChatScreen.init`: BetterChat's infinite-chat-box
fn meteor_chat_box(value: (), game: &mut Game<'_>) {
    if mod_meteor_client::modules::misc::better_chat::infinite_chat_box()
        && let Some(screen) = game.ui.chat_screen.as_mut()
    {
        screen.input.max_length = usize::MAX;
    }
    value
}
