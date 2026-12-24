// NoRender nausea: `renderLevel` spins by neither the portal nor the nausea intensity.
fn no_spin() -> ::core::ops::ControlFlow<glam::Mat4> {
    if mod_meteor_client::modules::render::no_render::on(|v| &v.nausea) {
        ::core::ops::ControlFlow::Break(glam::Mat4::IDENTITY)
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
