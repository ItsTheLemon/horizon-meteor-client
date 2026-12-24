// NoRender barrier-invisibility: barriers show their marker as if one were held.
fn no_marker_target(value: Option<&'static str>) -> Option<&'static str> {
    if mod_meteor_client::modules::render::no_render::on(|v| &v.barrier_invisibility) { Some("minecraft:barrier") } else { value }
}
