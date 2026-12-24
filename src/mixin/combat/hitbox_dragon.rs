// EntityMixin.onGetPickRadius (Hitboxes): the dragon's parts, entities of the dragon's own type.
fn hitbox_dragon(game: &Game<'_>, eye: [f64; 3], dir: [f64; 3], reach: f64) -> ::core::ops::ControlFlow<Option<(i32, f64, [f64; 3])>> {
    let Some(d) = game.dragon.as_ref().filter(|d| d.id != 0 && d.alive() && mod_meteor_client::modules::combat::hitboxes::value(d.id) != 0.0) else {
        return ::core::ops::ControlFlow::Continue(());
    };
    let best = (0..8).filter_map(|i| {
        let p = d.parts[i].0;
        let b = crate::game::remote::meteor_game::pick_box(d.id, d.part_box(i), 0.0, eye, dir, reach);
        super::ray_box(eye, dir, reach, b).map(|t| ((d.id + 1 + i as u32) as i32, t, [p.x, p.y, p.z]))
    }).min_by(|a, b| a.1.total_cmp(&b.1));
    ::core::ops::ControlFlow::Break(best)
}
