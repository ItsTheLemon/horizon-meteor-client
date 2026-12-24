// NoRender blindness and darkness, NoStatusEffects blindness: the fog is set up as if the player had neither.
fn no_effect_fog(
    tables: &horizon_client::fog::FogTables,
    state: &horizon_client::fog::FogState,
    input: &horizon_client::fog::FogInputs<'_>,
    operation: impl FnOnce(&horizon_client::fog::FogTables, &horizon_client::fog::FogState, &horizon_client::fog::FogInputs<'_>) -> FogData,
) -> FogData {
    use mod_meteor_client::modules::render::no_render::on;
    let blind = on(|v| &v.blindness)
        || mod_meteor_client::modules::player::no_status_effects::should_block("blindness");
    let dark = on(|v| &v.darkness);
    if !blind && !dark {
        return operation(tables, state, input);
    }
    let mut changed = horizon_client::fog::FogInputs { ..*input };
    if blind {
        changed.blindness = None;
    }
    if dark {
        changed.darkness = None;
    }
    operation(tables, state, &changed)
}
