// EntityMixin: Velocity's part of the pushes by entities, and none by a fake player with `doNotPush`.
fn entity_push(value: Vec3, game: &Game<'_>, before_player: bool) -> Vec3 {
    crate::game::remote::meteor_motion::on_entity_push(game, before_player, value)
}
