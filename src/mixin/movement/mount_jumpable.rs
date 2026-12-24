// LocalPlayerMixin.jumpableVehicle.
fn mount_jumpable(game: &Game<'_>) -> ::core::ops::ControlFlow<Option<u32>> {
    crate::game::remote::meteor_motion::on_jumpable(game)
}
