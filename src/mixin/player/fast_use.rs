// MinecraftMixin.onStartUseItemBeforeHands (DoItemUseEvent), then onStartUseItemHand (FastUse):
// `rightClickDelay` by the hand about to be used.
fn meteor_fast_use(
    game: &mut Game<'_>,
    key: &mod_api::InteractionKey,
    hand: &mod_api::Hand,
) -> ::core::ops::ControlFlow<InteractionDecision> {
    crate::game::remote::meteor_player::show_destroying(game);
    if *key != mod_api::InteractionKey::Use {
        return ::core::ops::ControlFlow::Continue(());
    }
    if *hand == mod_api::Hand::Main && crate::game::remote::meteor_player::item_use(game) {
        return ::core::ops::ControlFlow::Break(InteractionDecision { canceled: true, swing: false });
    }
    let stack = if *hand == mod_api::Hand::Off { game.offhand.as_ref() } else { game.held() };
    let item = stack.map_or("minecraft:air", |s| &*s.item);
    let block = game.items().get(item).is_some_and(|i| i.block.is_some());
    if let Some(ticks) = mod_meteor_client::modules::player::fast_use::item_use_cooldown(item, block) {
        game.use_delay = ticks;
    }
    ::core::ops::ControlFlow::Continue(())
}
