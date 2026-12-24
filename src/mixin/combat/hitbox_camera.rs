// ProjectileUtilMixin.modifyHitboxMargin (Hitboxes): the same through another entity's camera.
fn hitbox_camera(
    game: &Game<'_>,
    boxes: &mut Vec<(usize, Aabb)>,
    original: impl FnOnce(&Game<'_>, &mut Vec<(usize, Aabb)>) -> (),
) -> () {
    original(game, &mut *boxes);
    for (id, b) in boxes {
        let done = game.crystals.iter().any(|c| c.id == *id as u32) || game.interactions.contains_key(&(*id as i32));
        if !done {
            *b = crate::game::remote::meteor_game::wide_box(*id as u32, *b);
        }
    }
}
