// `.inventory`: the own items are back once the screen's are drawn.
fn meteor_view_end(value: (), game: &mut Game<'_>) {
    crate::game::remote::meteor_misc::view(game, false);
    value
}
