// `PacketEvent.Send` for PacketCanceller, PacketLogger and ServerSpoof.
fn meteor_packet_out(game: &Game<'_>, packet: &S) -> ::core::ops::ControlFlow<bool> {
    if game.remote.is_some() && crate::game::remote::meteor_misc::leaves(game, packet) {
        return ::core::ops::ControlFlow::Break(false);
    }
    ::core::ops::ControlFlow::Continue(())
}
