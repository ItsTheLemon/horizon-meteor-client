// MobMixin.isSaddled for the ridden mob.
fn mount_ride(game: &mut Game<'_>, keys: Keys, window: i32) -> ::core::ops::ControlFlow<Result<bool>> {
    crate::game::remote::meteor_motion::on_ride(game, keys, window)
}
