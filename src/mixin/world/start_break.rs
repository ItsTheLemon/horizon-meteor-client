// Meteor's `StartBreakingBlockEvent` (ClientPlayerInteractionManagerMixin.startDestroyBlock): a
// held attack on a block that is not being dug starts it again every tick.
fn start_break(game: &mut Game<'_>, start: bool) -> ::core::ops::ControlFlow<bool> {
    let Some(hit) = game.pick() else { return ::core::ops::ControlFlow::Continue(()) };
    // continueDestroyBlock waits for destroyDelay before it starts anything
    if !start && game.remote.as_ref().is_some_and(|r| r.destroy_delay > 0) {
        return ::core::ops::ControlFlow::Continue(());
    }
    let digging = game.remote.as_ref().and_then(|r| r.destroying).map(|d| d.0);
    if !(start || (!game.creative && digging != Some(hit.pos))) {
        return ::core::ops::ControlFlow::Continue(());
    }
    let state = game.world.block(hit.pos[0], hit.pos[1], hit.pos[2]);
    if game.res.facts().is_air(state) {
        return ::core::ops::ControlFlow::Continue(());
    }
    let breakable = game.creative || game.res.facts().get(state).hardness != -1.0;
    let (pos, face) = (hit.pos, hit.face);
    if crate::game::remote::meteor_player::during(game, || mod_meteor_client::modules::start_breaking(pos, face, breakable)) {
        return ::core::ops::ControlFlow::Break(false);
    }
    if crate::game::remote::meteor_player::instamine(game, pos, face) {
        return ::core::ops::ControlFlow::Break(true);
    }
    ::core::ops::ControlFlow::Continue(())
}
