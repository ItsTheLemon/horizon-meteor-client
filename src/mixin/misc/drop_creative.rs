// `DropItemsEvent` of `handleCreativeModeItemDrop`.
fn meteor_drop_creative(game: &Game<'_>, thrown: &ItemStack) -> ::core::ops::ControlFlow<()> {
    if mod_meteor_client::modules::misc::inventory_tweaks::drop_item(&thrown.item) || crate::game::remote::meteor_misc::misc_keeps(game, thrown) {
        return ::core::ops::ControlFlow::Break(());
    }
    ::core::ops::ControlFlow::Continue(())
}
