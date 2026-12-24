// EntityMixin.onGetPickRadius (Hitboxes): item frames.
fn hitbox_frames(game: &Game<'_>) -> ::core::ops::ControlFlow<Option<(usize, f64)>> {
    if !mod_meteor_client::modules::combat::hitboxes::active() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let hit = crate::game::remote::meteor_game::nearest(game, game.item_frames.iter().enumerate().filter(|(_, f)| {
        let mut canceled = false;
        let kind = if f.glow { "glow_item_frame" } else { "item_frame" };
        game.native_client_targeting(kind, f.id as i32, &mut canceled);
        !canceled
    }).map(|(i, f)| (i, f.id, 0.0, crate::game::remote::meteor_game::corners(f.bounds()))));
    ::core::ops::ControlFlow::Break(hit)
}
