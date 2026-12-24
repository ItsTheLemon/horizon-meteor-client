// NoRender beacon-beams.
fn no_beacon() -> ::core::ops::ControlFlow<()> {
    if mod_meteor_client::modules::render::no_render::on(|v| &v.beacon_beams) {
        ::core::ops::ControlFlow::Break(())
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
