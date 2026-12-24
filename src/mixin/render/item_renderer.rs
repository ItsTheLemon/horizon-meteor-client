// `ItemEntityRendererMixin`: while ItemPhysics is on, its renderer draws dropped items.
fn item_renderer() -> core::ops::ControlFlow<Option<Arc<Resolved<dyn EntityRenderer>>>> {
    if mod_meteor_client::modules::render::item_physics::active() {
        return core::ops::ControlFlow::Break(Some(meteor_item_renderer::item_physics()));
    }
    core::ops::ControlFlow::Continue(())
}
