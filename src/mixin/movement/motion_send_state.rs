// `LocalPlayer.sendChanges`: `SendMovementPacketsEvent` and the sneak key for the server alone.
fn motion_send_state(game: &mut Game<'_>, input: u8) -> ::core::ops::ControlFlow<()> {
    crate::game::remote::meteor_motion::on_send_state(game, input)
}
