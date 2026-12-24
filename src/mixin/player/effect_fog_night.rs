// LivingEntityMixin.hasEffect (NoStatusEffects): night vision on the fog.
fn meteor_effect_fog_night() -> ::core::ops::ControlFlow<f32> {
    if mod_meteor_client::modules::player::no_status_effects::should_block("night_vision") {
        return ::core::ops::ControlFlow::Break(0.0);
    }
    ::core::ops::ControlFlow::Continue(())
}
