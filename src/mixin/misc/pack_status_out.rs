// `PacketEvent.Send` of a `ServerboundResourcePackPacket`.
fn meteor_pack_status_out(id: u128, status: i32) -> ::core::ops::ControlFlow<()> {
    use mod_meteor_client::{client, modules::misc::server_spoof};
    let data = || ::std::format!("ServerboundResourcePackPacket[id={id:032x}, action={status}]");
    let cancelled = client::watches_packets() && client::packet_leaves("serverbound/minecraft:resource_pack", &data);
    if cancelled || server_spoof::hides_pack_status() {
        return ::core::ops::ControlFlow::Break(());
    }
    ::core::ops::ControlFlow::Continue(())
}
