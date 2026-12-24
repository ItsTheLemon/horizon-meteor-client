// ItemStackMixin.onStoppedUsing (StoppedUsingItemEvent).
fn meteor_using_stopped(value: (), game: &mut Game<'_>) {
    crate::game::remote::meteor_player::using_ended(game);
    value
}
