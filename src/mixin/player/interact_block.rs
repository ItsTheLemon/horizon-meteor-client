// MultiPlayerGameModeMixin.useItemOn (InteractBlockEvent): FAIL ends the click.
fn meteor_interact_block(game: &mut Game<'_>, hand: Hand) -> ::core::ops::ControlFlow<bool> {
    if crate::game::remote::meteor_player::interacting(game, false, hand) {
        return ::core::ops::ControlFlow::Break(true);
    }
    ::core::ops::ControlFlow::Continue(())
}
