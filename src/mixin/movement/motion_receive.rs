// `PacketEvent.Receive` of the movement packets.
fn motion_receive(
    game: &mut Game<'_>,
    packet: &C,
) -> ::core::ops::ControlFlow<Result<()>> {
    crate::game::remote::meteor_motion::on_receive(game, packet)
}
