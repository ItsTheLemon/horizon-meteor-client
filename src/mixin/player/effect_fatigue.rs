// LivingEntityMixin.hasEffect (NoStatusEffects): mining fatigue in `getDestroySpeed`.
fn meteor_effect_fatigue(value: f32, game: &Game<'_>) -> f32 {
    crate::game::remote::meteor_player::shown_effects(&game.potions.effects).map_or(value, |e| e.mining_fatigue_scale())
}
