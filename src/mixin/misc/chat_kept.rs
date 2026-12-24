// The end of keep-history: the chat that stood aside is back.
fn meteor_chat_kept(value: Result<()>, game: &mut Game<'_>) -> Result<()> {
    if let Some(chat) = crate::game::remote::meteor_misc::KEPT_CHAT.take() {
        game.ui.chat = chat;
    }
    value
}
