// `PacketEvent.Receive` with the packet's contents, `EntityAddedEvent` and `EntityRemovedEvent`.
fn meteor_received(game: &mut Game<'_>, packet: &C) {
    crate::game::remote::meteor_misc::received(game, packet);
}
