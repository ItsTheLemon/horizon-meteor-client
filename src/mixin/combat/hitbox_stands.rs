// EntityMixin.onGetPickRadius (Hitboxes): armor stands.
fn hitbox_stands(game: &Game<'_>) -> ::core::ops::ControlFlow<Option<(usize, f64, [f64; 3])>> {
    if !mod_meteor_client::modules::combat::hitboxes::active() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let hit = crate::game::remote::meteor_game::nearest(game, game.armor_stands.iter().enumerate().filter(|(_, a)| !a.marker).map(|(i, a)| (i, a.id, 0.0, game.client_armor_stand_bounds(a))));
    ::core::ops::ControlFlow::Break(hit.and_then(|(i, d)| { let (eye, dir) = game.aim()?; Some((i, d, ::core::array::from_fn(|k| eye[k] + dir[k] * d))) }))
}
