// NoRender totem-animation: the floating totem is drawn at no size.
fn no_totem() -> ::core::ops::ControlFlow<f32> {
    if mod_meteor_client::modules::render::no_render::on(|v| &v.totem_animation) {
        ::core::ops::ControlFlow::Break(0.0)
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
