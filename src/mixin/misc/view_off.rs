// `.inventory`: the screen's items are the other player's while they are drawn.
fn meteor_view_off(game: &mut Game<'_>) {
    crate::game::remote::meteor_misc::view(game, false);
}
