// EntityMixin.onGetPickRadius (Hitboxes): end crystals. Only picking asks this function; client_copy_bounds_for_id is below.
fn hitbox_crystal(bounds: Aabb, crystal: &super::dragon::Crystal) -> Aabb {
    crate::game::remote::meteor_game::wide_box(crystal.id, bounds)
}
