// ProjectileUtilMixin.modifyHitboxMargin (Hitboxes): an item with an attack range. The rest is attack_range_pick itself.
fn hitbox_range(
    game: &Game<'_>,
    range: &serde_json::Value,
) -> ::core::ops::ControlFlow<Option<Option<(usize, f64, [f64; 3])>>> {
    if !mod_meteor_client::modules::combat::hitboxes::active() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let Some(eye) = game.eye_position().map(v3) else { return ::core::ops::ControlFlow::Break(None) };
    let look = v3(super::view_vector(game.yaw, game.pitch));
    let reach = attack_reach(range, game.creative);
    let boxes: Vec<_> = game
        .pickable_mobs()
        .map(|(i, m)| (i, crate::game::remote::meteor_game::wide_box(m.id, m.bounds())))
        .collect();
    let hit = game.attack_range_pick_from(&boxes, eye, look, game.known_player_movement(), reach);
    ::core::ops::ControlFlow::Break(hit.map(|hit| {
        hit.map(|(i, at)| (i, eye.distance_squared(at).sqrt(), interact_location(at, game.mobs[i].position)))
    }))
}
