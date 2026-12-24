// MultiPlayerGameModeMixin.onInteract (InteractEntityEvent): FAIL goes on to the item.
fn meteor_interact_entity(game: &mut Game<'_>, hand: Hand) -> ::core::ops::ControlFlow<bool> {
    if crate::game::remote::meteor_player::interacting(game, true, hand) {
        return ::core::ops::ControlFlow::Break(false);
    }
    ::core::ops::ControlFlow::Continue(())
}
