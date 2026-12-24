// EntityMixin.onGetPickRadius (Hitboxes): minecarts.
fn hitbox_carts(game: &Game<'_>) -> ::core::ops::ControlFlow<Option<(usize, f64)>> {
    if !mod_meteor_client::modules::combat::hitboxes::active() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let hit = crate::game::remote::meteor_game::nearest(game, game.carts.iter().enumerate().map(|(i, c)| (i, c.id, 0.0, game.client_cart_bounds(c))));
    ::core::ops::ControlFlow::Break(hit)
}
