// The hovered text is where it is drawn, right of the heads.
fn meteor_chat_hover(value: f64, game: &Game<'_>) -> f64 {
    value - f64::from(mod_meteor_client::modules::misc::better_chat::head_room()) * game.ui.chat.options.scale
}
