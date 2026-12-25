// NoRender's camera overlays: what `Hud.extractCameraOverlays` is told about the player.
fn no_overlays(
    w: i32,
    h: i32,
    overlays: &horizon_client::hud_overlays::CameraOverlays,
    scope: &mut f32,
    operation: impl FnOnce(i32, i32, &horizon_client::hud_overlays::CameraOverlays, &mut f32) -> Vec<horizon_client::hud_layout::GuiDraw>,
) -> Vec<horizon_client::hud_layout::GuiDraw> {
    use mod_meteor_client::modules::render::no_render::on;
    let mut overlays = overlays.clone();
    if on(|v| &v.vignette) {
        overlays.vignette = None;
    }
    if on(|v| &v.spyglass_overlay) {
        overlays.scoping = false;
    }
    if on(|v| &v.pumpkin_overlay) {
        overlays.equipment.retain(|sprite| !sprite.contains("pumpkin"));
    }
    if on(|v| &v.powdered_snow_overlay) {
        overlays.ticks_frozen = 0;
        overlays.percent_frozen = 0.0;
    }
    if on(|v| &v.portal_overlay) {
        overlays.portal = [0.0, 0.0];
    }
    operation(w, h, &overlays, scope)
}
