// LivingEntityMixin.hasEffect (NoStatusEffects): night vision and conduit power on the lightmap.
fn meteor_effect_night(game: &Game<'_>) -> ::core::ops::ControlFlow<f32> {
    let night = mod_meteor_client::modules::player::no_status_effects::should_block("night_vision");
    let conduit = mod_meteor_client::modules::player::no_status_effects::should_block("conduit_power");
    if !(night || conduit) || (!night && game.potions.effects.get("night_vision").is_some()) {
        return ::core::ops::ControlFlow::Continue(());
    }
    if !conduit
        && game.potions.effects.get("conduit_power").is_some()
        && let Some(eye) = game.eye_position()
    {
        let in_water = game.camera_fog_type(eye) == mod_api::client::fog::FogType::Water;
        return ::core::ops::ControlFlow::Break(game.fog.water_vision(in_water));
    }
    ::core::ops::ControlFlow::Break(0.0)
}
