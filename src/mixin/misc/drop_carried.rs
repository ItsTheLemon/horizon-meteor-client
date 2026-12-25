// `DropItemsEvent` for a click outside the window on a server.
fn meteor_drop_carried(game: &Game<'_>) -> ::core::ops::ControlFlow<()> {
    match &game.carried {
        Some(s) if game.screen != Screen::Creative && (mod_meteor_client::modules::misc::inventory_tweaks::drop_item(&s.item) || crate::game::remote::meteor_misc::misc_keeps(game, s)) => {
            ::core::ops::ControlFlow::Break(())
        }
        _ => ::core::ops::ControlFlow::Continue(()),
    }
}
