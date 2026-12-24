// `PacketEvent.Send` of a packet a mod sends.
fn meteor_mod_packet_out(packet: &ServerboundPlayPacket) -> ::core::ops::ControlFlow<Result<(), SendPacketError>> {
    if mod_meteor_client::client::watches_packets() {
        let name = ::std::format!("serverbound/{}", packet.id);
        if mod_meteor_client::client::packet_leaves(&name, &|| ::std::format!("{:?}", packet.body)) {
            return ::core::ops::ControlFlow::Break(Ok(()));
        }
    }
    ::core::ops::ControlFlow::Continue(())
}
