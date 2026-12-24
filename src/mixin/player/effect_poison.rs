// LivingEntityMixin.hasEffect (NoStatusEffects).
fn meteor_effect_poison(value: bool) -> bool {
    value && !mod_meteor_client::modules::player::no_status_effects::should_block("poison")
}
