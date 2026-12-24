// LivingEntityMixin.hasEffect (NoStatusEffects): what motion and damage read.
fn meteor_effect_status(
    value: horizon_client::effects::StatusFlags,
    game: &Game<'_>,
) -> horizon_client::effects::StatusFlags {
    crate::game::remote::meteor_player::shown_effects(&game.potions.effects).map_or(value, |e| e.status())
}
