// `VisGraphMixin` (`ChunkOcclusionEvent`): the frame is drawn without Horizon's cave culling. The player's own
// setting is back before anything can save it.
fn no_cave_culling(game: &mut Game<'_>, operation: impl FnOnce(&mut Game<'_>) -> Result<bool>) -> Result<bool> {
    let own = game.settings.horizon.cave_culling;
    if own && mod_meteor_client::modules::render::no_render::cave_culling_off() {
        game.settings.horizon.cave_culling = false;
    }
    let drawn = operation(game);
    game.settings.horizon.cave_culling = own;
    drawn
}
