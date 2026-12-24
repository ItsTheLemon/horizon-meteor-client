// LocalPlayerMixin.onUpdateTargetedEntity (NoMiningTrace), for the pick block key.
fn meteor_trace_pick(value: Option<Option<i32>>, game: &Game<'_>) -> Option<Option<i32>> {
    value.filter(|_| !crate::game::remote::meteor_player::traced(game, true))
}
