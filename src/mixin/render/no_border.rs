// NoRender world-border.
fn no_border() -> ::core::ops::ControlFlow<Option<horizon_client::gfx::BorderDraw>> {
    if mod_meteor_client::modules::render::no_render::on(|v| &v.world_border) {
        ::core::ops::ControlFlow::Break(None)
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
