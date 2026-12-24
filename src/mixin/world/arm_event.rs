fn meteor_arm_event(game: &mut Game<'_>) {
    crate::game::remote::meteor_native::arm_event(game);
    crate::game::remote::meteor_misc::arm(game);
}
