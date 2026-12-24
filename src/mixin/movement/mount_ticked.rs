// The mount moved: `entity.setYRot`.
fn mount_ticked(game: &mut Game<'_>, m: &mut Mob) {
    crate::game::remote::meteor_motion::on_mount_ticked(game, m);
}
