// `SkyRendererMixin.extractRenderState`: no sun, moon or stars under the End's sky.
fn ambience_no_overworld() -> ::core::ops::ControlFlow<bool> {
    match mod_meteor_client::modules::world::ambience::END_SKY.rgb() {
        Some(_) => ::core::ops::ControlFlow::Break(false),
        None => ::core::ops::ControlFlow::Continue(()),
    }
}
