// Meteor's `InteractBlockEvent` (ClientPlayerInteractionManagerMixin.useItemOn), cancelled: `FAIL`,
// which ends the click.
fn use_block(game: &mut Game<'_>) -> ::core::ops::ControlFlow<bool> {
    match game.pick() {
        Some(hit) if mod_meteor_client::modules::pick_block(hit.pos) => ::core::ops::ControlFlow::Break(true),
        _ => ::core::ops::ControlFlow::Continue(()),
    }
}
