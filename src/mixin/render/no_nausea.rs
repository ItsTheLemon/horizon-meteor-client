// NoRender nausea: neither the overlay nor the spinning world.
fn no_nausea() -> ::core::ops::ControlFlow<f32> {
    if mod_meteor_client::modules::render::no_render::on(|v| &v.nausea) {
        ::core::ops::ControlFlow::Break(0.0)
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
