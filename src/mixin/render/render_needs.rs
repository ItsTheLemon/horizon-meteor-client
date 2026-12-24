// Chams reads and paints the entities' vertices: they are posed and marked for it.
fn render_needs(needs: &mut RenderNeeds) {
    if mod_meteor_client::modules::render::chams::wants_cpu_models() {
        needs.entity_spans = true;
    }
}
