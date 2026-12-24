fn meteor_free_look_camera(value: Option<CameraEntity>) -> Option<CameraEntity> {
    let Some((yaw, pitch)) = mod_meteor_client::modules::render::free_look::camera() else { return value };
    value.map(|mut e| {
        e.y_rot = yaw;
        e.y_rot_o = yaw;
        e.x_rot = pitch;
        e.x_rot_o = pitch;
        e
    })
}
