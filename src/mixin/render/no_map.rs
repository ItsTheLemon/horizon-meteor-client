// NoRender map-contents.
fn no_map() -> ::core::ops::ControlFlow<()> {
    if mod_meteor_client::modules::render::no_render::on(|v| &v.map_contents) {
        ::core::ops::ControlFlow::Break(())
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
