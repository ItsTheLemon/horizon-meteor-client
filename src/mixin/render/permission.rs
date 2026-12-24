// Waypoints' TP button is an operator's only.
fn permission(game: &Game<'_>) {
    mod_meteor_client::note_permission(game.ui.registries.permission as i32);
}
