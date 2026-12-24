// EntityMixin.onGetPickRadius (Hitboxes): projectiles, whose own radius it replaces.
fn hitbox_shots(game: &Game<'_>) -> ::core::ops::ControlFlow<Option<(usize, f64)>> {
    if !mod_meteor_client::modules::combat::hitboxes::active() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let hit = crate::game::remote::meteor_game::nearest(game, game.creatures.projectiles.iter().enumerate().filter(|(_, p)| game.attackable_projectile(p)).map(|(i, p)| (i, p.id, pick_radius(p), game.client_projectile_bounds(p))));
    ::core::ops::ControlFlow::Break(hit)
}
