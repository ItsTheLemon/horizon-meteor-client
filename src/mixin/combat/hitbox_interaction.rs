// EntityMixin.onGetPickRadius (Hitboxes): interaction entities, for picking and the hitbox renderer.
fn hitbox_interaction(bounds: Aabb, id: u32) -> Aabb {
    crate::game::remote::meteor_game::wide_box(id, bounds)
}
