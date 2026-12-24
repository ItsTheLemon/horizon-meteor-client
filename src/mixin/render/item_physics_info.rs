// What ItemPhysics reads off an item's model, taken as the game hands the item to a renderer.
fn item_physics_info(game: &Game<'_>, state: &EntityRenderState) {
    use mod_meteor_client::modules::render::item_physics;
    if !item_physics::active() {
        return;
    }
    let Some(api) = state.item.as_ref().and_then(|i| i.stack.as_ref()) else { return };
    let Ok(stack) = crate::game::api_values::stack_value(api) else { return };
    let resolve = |display| {
        game.resolve_item_uncached_into(&stack, display, None, state.id as i32, horizon_client::cit::Hand::Main, Vec::new())
    };
    let ground = resolve(horizon_assets::item_model::DisplayContext::Ground);
    let bare = resolve(horizon_assets::item_model::DisplayContext::None);
    let layers = ground
        .layers
        .iter()
        .enumerate()
        .filter_map(|(i, layer)| {
            // With no display context a layer's matrix is its centring and local transform, so
            // the ground transform is what is left of this layer's matrix without it.
            let local = bare
                .layers
                .get(i)
                .filter(|b| bare.layers.len() == ground.layers.len() && std::sync::Arc::ptr_eq(&b.extents, &layer.extents))
                .map_or(glam::Mat4::IDENTITY, |b| glam::Mat4::from_translation(glam::Vec3::splat(0.5)) * b.matrix);
            let transform = layer.matrix * local.inverse();
            let (scale, rotation, _) = transform.to_scale_rotation_translation();
            if !transform.is_finite() || scale.to_array().iter().any(|s| s.abs() < 1.0e-6) || !rotation.is_finite() {
                return None;
            }
            let (axis, angle) = rotation.to_axis_angle();
            // A special model has no quads for Java to measure.
            let corners: &[glam::Vec3] = match layer.geometry {
                horizon_client::item_render::LayerGeometry::Quads(_) => &layer.extents,
                _ => &[],
            };
            let (flat, offset_y, offset_z) = item_physics::model_info(corners.iter().map(|c| c.to_array()));
            Some(item_physics::Layer {
                translation: transform.transform_point3(glam::Vec3::splat(0.5)).to_array(),
                axis: axis.to_array(),
                degrees: angle.to_degrees(),
                scale: scale.to_array(),
                flat,
                offset_y,
                offset_z,
            })
        })
        .collect();
    item_physics::note(state.id, layers);
}
