// `MinecraftMixin.pick`: in freecam the crosshair picks from the camera.
fn freecam_aim() -> ::core::ops::ControlFlow<Option<([f64; 3], [f64; 3])>> {
    match mod_meteor_client::freecam::aim() {
        Some((from, yaw, pitch)) => ::core::ops::ControlFlow::Break(Some((from, pick_view_vector(yaw, pitch)))),
        None => ::core::ops::ControlFlow::Continue(()),
    }
}
