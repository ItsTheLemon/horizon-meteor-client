// MinecraftMixin.onStartAttack: `DoAttackEvent`.
fn do_attack(game: &mut Game<'_>) {
    crate::game::remote::meteor_game::start_attack(game);
}
