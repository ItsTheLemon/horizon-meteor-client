// EntityHitboxDebugRendererMixin (Hitboxes): F3+B draws the widened boxes. The rest is debug_gizmos itself.
fn hitbox_debug(game: &Game<'_>, alpha: f32, camera: [f64; 3], show_entity_hitboxes: bool) -> ::core::ops::ControlFlow<Gizmos> {
    if !show_entity_hitboxes || !mod_meteor_client::modules::combat::hitboxes::active() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let mut g = game.debug_gizmos(alpha, camera, false);
    let singleplayer_server = game.has_singleplayer_server();
    let show_local_server = show_local_server_entity_hitboxes();
    game.for_each_debug_hitbox(alpha, |id, _, part_of, shape| {
        let [min, max] = shape.bounds;
        if part_of.is_some() {
            draw_dragon_part(&mut g, shape.bounds);
            return;
        }
        let v = if game.interactions.contains_key(&(id as i32)) { 0.0 } else { mod_meteor_client::modules::combat::hitboxes::value(id) };
        let (min, max) = (min.map(|c| c - v), max.map(|c| c + v));
        if let Some(delta) = shape.mob_motion {
            for view in mob_hitbox_views(min, max, shape.position, shape.eye, shape.view, delta, shape.vehicle_slab, singleplayer_server, show_local_server) {
                g.show_hitboxes(&view);
            }
        } else {
            g.entity_box(min, max, shape.position, shape.eye, shape.living, shape.view);
        }
    });
    ::core::ops::ControlFlow::Break(g)
}
