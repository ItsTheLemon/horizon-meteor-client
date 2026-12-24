// `AbstractContainerScreenMixin.onMouseDragged`: Shift moves what the mouse passes over.
fn meteor_drag_move(game: &mut Game<'_>) {
    if game.inv_double_click || !game.has_shift_down() || !mod_meteor_client::modules::misc::inventory_tweaks::mouse_drag_item_move() {
        return;
    }
    if let Some(slot) = game.inventory_target().0
        && game.slot_view(slot).is_some()
        && game.inventory_quick_move(slot)
        && let Some(key) = game.container
    {
        game.container_changed(key);
    }
}
