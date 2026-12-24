// LocalPlayerMixin.getJumpRidingScale and jumpableVehicle.
fn mount_charge(game: &mut Game<'_>, i: usize, keys: Keys) -> ::core::ops::ControlFlow<f32> {
    crate::game::remote::meteor_motion::on_charge(game, i, keys)
}
