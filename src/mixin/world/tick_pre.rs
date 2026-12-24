fn meteor_tick_pre(game: &mut Game<'_>) {
    crate::game::remote::meteor_native::arm(game);
    crate::game::remote::meteor_misc::arm(game);
    crate::game::remote::meteor_player::arm(game);
    crate::game::remote::meteor_motion::arm(game);
}
