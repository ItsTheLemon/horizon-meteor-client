// LivingEntityMixin.hasEffect (NoStatusEffects): the darkness fog.
fn meteor_effect_fog_dark() -> ::core::ops::ControlFlow<Option<f32>> {
    if mod_meteor_client::modules::player::no_status_effects::should_block("darkness") {
        return ::core::ops::ControlFlow::Break(None);
    }
    ::core::ops::ControlFlow::Continue(())
}
