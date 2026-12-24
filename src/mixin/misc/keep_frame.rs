// InventoryTweaks: a kept item does not go into an item frame.
fn meteor_keep_frame(game: &mut Game<'_>, hand: Hand) -> ::core::ops::ControlFlow<bool> {
    if crate::game::remote::meteor_misc::keeps_from_frame(game, hand) {
        return ::core::ops::ControlFlow::Break(false);
    }
    ::core::ops::ControlFlow::Continue(())
}
