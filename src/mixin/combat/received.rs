// `PacketEvent.Receive` with the packet's contents, and `EntityRemovedEvent`.
fn received(game: &mut Game<'_>, packet: &C) {
    crate::game::remote::meteor_game::received(game, packet);
}
