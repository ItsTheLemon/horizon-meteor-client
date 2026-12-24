// `DropItemsEvent` of `handleCreativeModeItemDrop`.
fn meteor_drop_creative(thrown: &ItemStack) -> ::core::ops::ControlFlow<()> {
    if mod_meteor_client::modules::misc::inventory_tweaks::drop_item(&thrown.item) {
        return ::core::ops::ControlFlow::Break(());
    }
    ::core::ops::ControlFlow::Continue(())
}
