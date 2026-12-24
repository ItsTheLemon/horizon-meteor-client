// `Hud.onDisconnected`: BetterChat's keep-history. The game clears its chat when it joins the next
// server; the chat stands aside meanwhile.
fn meteor_chat_keep(game: &mut Game<'_>) {
    if mod_meteor_client::modules::misc::better_chat::keep_history() {
        crate::game::remote::meteor_misc::KEPT_CHAT.set(Some(::std::mem::take(&mut game.ui.chat)));
    }
}
