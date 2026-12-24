// MinecraftMixin.handleKeybindsModifyIsUsingItem (Multitask).
fn meteor_multitask_using() -> ::core::ops::ControlFlow<bool> {
    if mod_meteor_client::modules::player::multitask::first_check() {
        return ::core::ops::ControlFlow::Break(false);
    }
    ::core::ops::ControlFlow::Continue(())
}
