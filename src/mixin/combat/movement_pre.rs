// LocalPlayerMixin: `SendMovementPacketsEvent.Pre`.
fn movement_pre(game: &mut Game<'_>, input: u8) {
    crate::game::remote::meteor_game::movement_pre(game, input);
}
