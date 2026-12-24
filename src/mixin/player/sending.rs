// ConnectionMixin's PacketEvent.Send, for SpeedMine.
fn meteor_sending(game: &Game<'_>, packet: &horizon_protocol::packets::play::Serverbound) {
    crate::game::remote::meteor_player::sending(game, packet);
}
