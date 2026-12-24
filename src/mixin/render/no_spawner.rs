// NoRender spawner-entities.
fn no_spawner() -> ::core::ops::ControlFlow<()> {
    if mod_meteor_client::modules::render::no_render::on(|v| &v.spawner_entities) {
        ::core::ops::ControlFlow::Break(())
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
