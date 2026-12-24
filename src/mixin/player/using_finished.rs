// ItemStackMixin.onFinishUsing (FinishUsingItemEvent).
fn meteor_using_finished(game: &mut Game<'_>) {
    crate::game::remote::meteor_player::using_ended(game);
}
