// Chams shows entities behind walls: Horizon's culling must not leave them out (vanilla has none).
fn chams_culling(value: EntityCullingMode) -> EntityCullingMode {
    if mod_meteor_client::modules::render::chams::shows_hidden() {
        return EntityCullingMode::Off;
    }
    value
}
