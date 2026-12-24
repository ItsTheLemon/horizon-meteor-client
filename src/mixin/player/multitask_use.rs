// MinecraftMixin.startUseItemModifyIsBreakingBlock (Multitask): not destroying, for that one check.
fn meteor_multitask_use(game: &mut Game<'_>) {
    crate::game::remote::meteor_player::hide_destroying(game);
}
