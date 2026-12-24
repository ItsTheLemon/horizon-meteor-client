// EntityMixin.onGetPickRadius (Hitboxes): paintings.
fn hitbox_paintings(game: &Game<'_>) -> ::core::ops::ControlFlow<Option<(usize, f64)>> {
    if !mod_meteor_client::modules::combat::hitboxes::active() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let hit = crate::game::remote::meteor_game::nearest(game, game.paintings.iter().enumerate().filter(|(_, p)| {
        let mut canceled = false;
        game.native_client_targeting("painting", p.id as i32, &mut canceled);
        !canceled
    }).map(|(i, p)| (i, p.id, 0.0, crate::game::remote::meteor_game::corners(p.bounds()))));
    ::core::ops::ControlFlow::Break(hit)
}
