// EntityMixin.onGetPickRadius (Hitboxes): cushions.
fn hitbox_cushions(game: &Game<'_>) -> ::core::ops::ControlFlow<Option<(usize, f64, [f64; 3])>> {
    if !mod_meteor_client::modules::combat::hitboxes::active() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let hit = crate::game::remote::meteor_game::nearest(game, game.cushions.iter().enumerate().map(|(i, c)| (i, c.id, 0.0, crate::game::remote::meteor_game::corners(c.bounds()))));
    ::core::ops::ControlFlow::Break(hit.and_then(|(i, d)| { let (eye, dir) = game.aim()?; Some((i, d, ::core::array::from_fn(|k| eye[k] + dir[k] * d))) }))
}
