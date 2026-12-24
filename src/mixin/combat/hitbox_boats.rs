// EntityMixin.onGetPickRadius (Hitboxes): boats.
fn hitbox_boats(game: &Game<'_>) -> ::core::ops::ControlFlow<Option<(usize, f64)>> {
    if !mod_meteor_client::modules::combat::hitboxes::active() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let hit = crate::game::remote::meteor_game::nearest(game, game.boats.iter().enumerate().map(|(i, b)| (i, b.id, 0.0, game.client_boat_bounds(b))));
    ::core::ops::ControlFlow::Break(hit)
}
