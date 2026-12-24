// BlockBreakingCooldownEvent, second half.
fn meteor_mining_end(value: bool, game: &mut Game<'_>) -> bool {
    crate::game::remote::meteor_player::mining_end(game);
    value
}
