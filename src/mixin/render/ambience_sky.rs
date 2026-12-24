// `SkyRendererMixin.extractRenderState`: the sky colour.
fn ambience_sky(sky: &mut horizon_client::environment::Sky) {
    if let Some([r, g, b, _]) = mod_meteor_client::modules::world::ambience::SKY.floats() {
        sky.sky_color = [r, g, b];
    }
}
