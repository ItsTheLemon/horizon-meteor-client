// BlockBreakingCooldownEvent, first half: see `mining_start` in native/player.rs.
fn meteor_mining_start(game: &mut Game<'_>, start: bool) {
    crate::game::remote::meteor_player::mining_start(game, start);
}
