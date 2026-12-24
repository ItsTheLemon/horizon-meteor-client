// NoRender block-break-overlay.
fn no_cracks() -> ::core::ops::ControlFlow<Vec<([i32; 3], CrackSprite)>> {
    if mod_meteor_client::modules::render::no_render::on(|v| &v.block_break_overlay) {
        ::core::ops::ControlFlow::Break(Vec::new())
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
