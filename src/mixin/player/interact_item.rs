// MultiPlayerGameModeMixin.onInteractItem (InteractItemEvent): the module's SUCCESS.
fn meteor_interact_item(game: &mut Game<'_>, hand: Hand) -> ::core::ops::ControlFlow<bool> {
    if crate::game::remote::meteor_player::interact_item(game, hand) {
        return ::core::ops::ControlFlow::Break(true);
    }
    ::core::ops::ControlFlow::Continue(())
}
