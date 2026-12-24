// ProjectileUtilMixin.modifyHitboxMargin (Hitboxes): what a spear goes through.
fn hitbox_stab(game: &Game<'_>) -> ::core::ops::ControlFlow<Vec<(usize, Aabb)>> {
    if !mod_meteor_client::modules::combat::hitboxes::active() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let own = game.player.as_ref().map_or(0, |p| p.entity_id as u32);
    let boxes = game.mobs.iter().enumerate().filter(|(_, m)| {
        m.alive() && !m.removed && !shares_root_vehicle(&game.mobs, (own, game.riding), (m.id, m.extra.mount))
    });
    ::core::ops::ControlFlow::Break(boxes.map(|(i, m)| (i, crate::game::remote::meteor_game::wide_box(m.id, m.bounds()))).collect())
}
