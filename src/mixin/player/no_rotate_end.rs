// ClientPacketListenerMixin.onHandleMovePlayerReturn (NoRotate).
fn meteor_no_rotate_end(value: Result<()>, game: &mut Game<'_>) -> Result<()> {
    crate::game::remote::meteor_player::restore_look(game);
    value
}
