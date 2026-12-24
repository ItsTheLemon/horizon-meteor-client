// LocalPlayerMixin.onUpdateTargetedEntity (NoMiningTrace): the block behind is the target.
fn meteor_trace_targeted(game: &Game<'_>) -> ::core::ops::ControlFlow<bool> {
    if crate::game::remote::meteor_player::traced(game, true) {
        return ::core::ops::ControlFlow::Break(false);
    }
    ::core::ops::ControlFlow::Continue(())
}
