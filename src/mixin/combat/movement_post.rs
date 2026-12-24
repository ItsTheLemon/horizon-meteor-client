// LocalPlayerMixin: `SendMovementPacketsEvent.Post`.
fn movement_post(value: (), game: &mut Game<'_>) -> () {
    crate::game::remote::meteor_game::movement_post(game);
    value
}
