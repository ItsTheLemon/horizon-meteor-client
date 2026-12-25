// `DropItemsEvent` for the drop key.
fn meteor_drop_key(game: &Game<'_>) -> ::core::ops::ControlFlow<()> {
    match &game.inventory[game.selected] {
        Some(s) if mod_meteor_client::modules::misc::inventory_tweaks::drop_item(&s.item) || crate::game::remote::meteor_misc::misc_keeps(game, s) => ::core::ops::ControlFlow::Break(()),
        _ => ::core::ops::ControlFlow::Continue(()),
    }
}
