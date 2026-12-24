// XCarry: the grid is back once the closing has emptied it.
fn meteor_grid_kept(value: (), game: &mut Game<'_>) -> () {
    crate::game::remote::meteor_misc::KEPT_GRID.with_borrow(|kept| {
        if let Some((grid, result)) = kept {
            game.craft_grid.clone_from(grid);
            if let Some(r) = game.remote.as_mut() {
                r.craft_result = result.clone();
            }
        }
    });
    value
}
