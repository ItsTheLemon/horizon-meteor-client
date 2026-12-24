// ClientLevelMixin: `EntityAddedEvent`.
fn applied(value: Result<()>, game: &mut Game<'_>) -> Result<()> {
    crate::game::remote::meteor_game::applied(game);
    value
}
