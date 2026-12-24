// XCarry: the inventory's crafting grid, which the server keeps while it is not told of the closing.
fn meteor_grid_keep(game: &mut Game<'_>) {
    use crate::game::remote::meteor_misc::KEPT_GRID;
    if !mod_meteor_client::modules::misc::inventory_tweaks::keeps_grid() {
        KEPT_GRID.set(None);
    } else if game.remote.as_ref().is_some_and(|r| r.menu.as_ref().is_none()) {
        let result = game.remote.as_ref().and_then(|r| r.craft_result.clone());
        KEPT_GRID.set(Some((game.craft_grid.clone(), result)));
    }
}
