// Multitask: a use that ended before its first hand puts `is_destroying` back here.
fn meteor_multitask_used(value: (), game: &mut Game<'_>) {
    crate::game::remote::meteor_player::show_destroying(game);
    value
}
