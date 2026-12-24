fn meteor_camera_clip(view: &mut horizon_client::camera::Camera, game: &mut Game<'_>, partial: f32, kind: CameraType) {
    let Some(distance) = mod_meteor_client::modules::render::camera_tweaks::clip_distance() else { return };
    let Some(mut entity) = game.player_camera_entity() else { return };
    if let Some((yaw, pitch)) = mod_meteor_client::modules::render::free_look::camera() {
        entity.y_rot = yaw;
        entity.y_rot_o = yaw;
        entity.x_rot = pitch;
        entity.x_rot_o = pitch;
    }
    view.align_with_entity_distance(&entity, partial, kind, |_| distance, |_, _| None);
}
