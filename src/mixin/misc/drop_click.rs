// `DropItemsEvent` for a throw from a slot, or the cursor's stack outside the window.
fn meteor_drop_click(game: &Game<'_>, ops: &[(Option<usize>, i32, horizon_client::menu::Input)]) -> ::core::ops::ControlFlow<bool> {
    use mod_meteor_client::modules::misc::inventory_tweaks::drop_item;
    // the creative screen clicks its own menu
    if game.screen != Screen::Creative {
        for &(slot, _, input) in ops {
            let stack = match slot {
                None => game.carried.clone(),
                Some(slot) if input == horizon_client::menu::Input::Throw => game.slot_view(slot),
                Some(_) => None,
            };
            if stack.is_some_and(|s| drop_item(&s.item) || crate::game::remote::meteor_misc::misc_keeps(game, &s)) {
                return ::core::ops::ControlFlow::Break(true);
            }
        }
    }
    ::core::ops::ControlFlow::Continue(())
}
