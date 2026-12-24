// NoRender map-markers: no decoration finds its sprite, so none is drawn.
fn no_markers(value: &str) -> &str {
    if mod_meteor_client::modules::render::no_render::on(|v| &v.map_markers) { "" } else { value }
}
