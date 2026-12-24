// `PacketEvent.Send` and `Sent` of the movement packets.
fn motion_send(game: &Game<'_>, packet: &S) -> ::core::ops::ControlFlow<bool> {
    crate::game::remote::meteor_motion::on_send(game, packet)
}
