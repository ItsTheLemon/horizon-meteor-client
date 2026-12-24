// InventoryTweaks: a kept item does not go into a decorated pot.
fn meteor_keep_pot(game: &mut Game<'_>, hand: Hand) -> ::core::ops::ControlFlow<bool> {
    if crate::game::remote::meteor_misc::keeps_from_pot(game, hand) {
        return ::core::ops::ControlFlow::Break(true);
    }
    ::core::ops::ControlFlow::Continue(())
}
