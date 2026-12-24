// PlayerMixin.onGetBlockBreakingSpeed (SpeedMine).
fn meteor_break_speed(value: f32, game: &Game<'_>, state: horizon_world::registry::BlockStateId) -> f32 {
    crate::game::remote::meteor_player::break_speed(game, state, value)
}
