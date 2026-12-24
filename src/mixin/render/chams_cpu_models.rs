// Chams works on the entities' vertices: no posing on the GPU while it needs them.
fn chams_cpu_models(value: bool) -> bool {
    value && !mod_meteor_client::modules::render::chams::wants_cpu_models()
}
