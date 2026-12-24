// NoRender enchantment-glint.
fn no_glint() -> ::core::ops::ControlFlow<bool> {
    if mod_meteor_client::modules::render::no_render::on(|v| &v.enchantment_glint) {
        ::core::ops::ControlFlow::Break(false)
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
