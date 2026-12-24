// An entity's real box stays as it is (Hitboxes changes only what picks and draws it).
fn hitbox_plain(game: &Game<'_>, id: u32) -> ::core::ops::ControlFlow<Option<Aabb>> {
    let v = mod_meteor_client::modules::combat::hitboxes::value(id);
    if v == 0.0 {
        return ::core::ops::ControlFlow::Continue(());
    }
    let wide = if let Some(c) = game.crystals.iter().find(|c| c.id == id) {
        game.client_crystal_bounds(c)
    } else if let Some(i) = game.interactions.get(&(id as i32)) {
        game.client_interaction_bounds(id, i)
    } else {
        return ::core::ops::ControlFlow::Continue(());
    };
    ::core::ops::ControlFlow::Break(Some(wide.inflate(Vec3::new(-v, -v, -v))))
}
