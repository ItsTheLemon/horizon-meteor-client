// NoRender's camera overlays (`Hud.extractCameraOverlays`).
fn no_overlays(overlay: mod_api::CameraOverlay, texture: &str) -> ::core::ops::ControlFlow<Option<f32>> {
    use mod_api::CameraOverlay;
    use mod_meteor_client::modules::render::no_render::on;
    let hidden = match overlay {
        CameraOverlay::Vignette => on(|v| &v.vignette),
        CameraOverlay::Spyglass => on(|v| &v.spyglass_overlay),
        CameraOverlay::Equipment => texture.contains("pumpkin") && on(|v| &v.pumpkin_overlay),
        CameraOverlay::PowderSnow => on(|v| &v.powdered_snow_overlay),
        CameraOverlay::Portal => on(|v| &v.portal_overlay),
        _ => false,
    };
    if hidden { ::core::ops::ControlFlow::Break(None) } else { ::core::ops::ControlFlow::Continue(()) }
}
