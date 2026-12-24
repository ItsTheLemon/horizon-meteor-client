// MobMixin.isSaddled for the ridden mob.
fn mount_drives(game: &Game<'_>, m: &Mob) -> ::core::ops::ControlFlow<bool> {
    crate::game::remote::meteor_motion::on_drives(game, m)
}
