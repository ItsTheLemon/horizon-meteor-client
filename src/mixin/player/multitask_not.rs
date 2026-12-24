// MinecraftMixin.continueAttackModifyIsUsingItem (Multitask).
fn meteor_multitask_not(value: bool) -> bool {
    value && !mod_meteor_client::modules::player::multitask::active()
}
