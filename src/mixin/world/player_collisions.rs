// Collisions' `blocks` and `magma`.
fn meteor_player_collisions(mut value: Vec<Aabb>, game: &Game<'_>) -> Vec<Aabb> {
    crate::game::remote::meteor_sync::collision_boxes(game, &mut value);
    value
}
