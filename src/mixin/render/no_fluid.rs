// NoRender liquid-overlay: `Camera.getFluidInCamera` answers NONE (overlay, fog and FOV).
fn no_fluid() -> ::core::ops::ControlFlow<CameraFluid> {
    if mod_meteor_client::modules::render::no_render::on(|v| &v.liquid_overlay) {
        ::core::ops::ControlFlow::Break(CameraFluid::None)
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
