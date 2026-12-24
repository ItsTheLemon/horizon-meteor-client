// Horizon anchors the first-person hands to the camera from before `camera_pose` moved it, so in
// freecam they would stay behind as it turns. Vanilla draws them in view space: anchor them to the
// pose that is drawn (the player does not turn, so there is no sway).
fn freecam_hand(value: glam::Mat4) -> glam::Mat4 {
    match mod_meteor_client::freecam::hand() {
        Some((yaw, pitch)) => horizon_client::camera::view_matrix(yaw, pitch).inverse(),
        None => value,
    }
}
