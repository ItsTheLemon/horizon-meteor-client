// `SkyRendererMixin.extractRenderState`: the End's skybox.
fn ambience_end() -> ::core::ops::ControlFlow<bool> {
    match mod_meteor_client::modules::world::ambience::END_SKY.rgb() {
        Some(_) => ::core::ops::ControlFlow::Break(true),
        None => ::core::ops::ControlFlow::Continue(()),
    }
}
