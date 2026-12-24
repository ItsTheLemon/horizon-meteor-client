// `.inventory`: the screen's items are the other player's while they are drawn.
fn meteor_view_on(game: &mut Game<'_>) {
    crate::game::remote::meteor_misc::view(game, true);
}
