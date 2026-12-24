// LivingEntityMixin.hasEffect (NoStatusEffects): haste and conduit power in `getDestroySpeed`.
fn meteor_effect_haste(value: f32, game: &Game<'_>) -> f32 {
    crate::game::remote::meteor_player::shown_effects(&game.potions.effects).map_or(value, |e| e.haste_mining_factor())
}
