// ClientPacketListenerMixin.onHandleMovePlayerHead (NoRotate).
fn meteor_no_rotate_head(game: &mut Game<'_>) {
    crate::game::remote::meteor_player::keep_look(game);
}
