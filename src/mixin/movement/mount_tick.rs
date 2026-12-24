// The driven mount's `Entity.move` goes through EntityMoveEvent.
fn mount_tick(game: &mut Game<'_>, m: &mut Mob) {
    crate::game::remote::meteor_motion::on_mount_tick(game, m);
}
