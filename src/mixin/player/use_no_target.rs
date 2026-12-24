// Meteor's `ItemUseCrosshairTargetEvent` (MinecraftMixin.startUseItem): `event.target = null`.
fn meteor_use_no_target() -> ::core::ops::ControlFlow<bool> {
    if mod_meteor_client::modules::item_use_no_target() {
        return ::core::ops::ControlFlow::Break(false);
    }
    ::core::ops::ControlFlow::Continue(())
}
