// NoRender message-signature-indicator.
fn no_chat_indicator(game: &mut horizon_client::game::Game<'_>) {
    if mod_meteor_client::modules::render::no_render::on(|v| &v.message_signature_indicator) {
        game.ui.chat.hide_indicator = true;
    }
}
