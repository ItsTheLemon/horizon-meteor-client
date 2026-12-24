// EntityMixin.onGetPickRadius (Hitboxes): what the crosshair meets of a mob or a player. The game's own
// search, over the widened boxes, while the module is on.
fn hitbox_mobs(
    mobs: &[Mob],
    eye: [f64; 3],
    dir: [f64; 3],
    reach: f64,
    skipped: [Option<u32>; 2],
    camera_root: Option<u32>,
    parent_of: &dyn Fn(u32) -> Option<u32>,
) -> ::core::ops::ControlFlow<Option<(usize, f64, [f64; 3])>> {
    use ::core::ops::ControlFlow::{Break, Continue};
    if !::mod_meteor_client::modules::combat::hitboxes::active() {
        return Continue(());
    }
    let mut best: Option<(usize, f64, [f64; 3])> = None;
    for (i, m) in mobs.iter().enumerate() {
        if m.removed
            || m.extra.spectator
            || skipped.contains(&Some(m.id))
            || camera_root.is_some_and(|root| root_with_parents(m.id, parent_of) == root)
        {
            continue;
        }
        let bounds = crate::game::remote::meteor_game::pick_box(m.id, m.bounds(), 0.0, eye, dir, reach);
        if let Some(t) = ray_box(eye, dir, reach, bounds)
            && (t > 0.0 || mob_can_be_picked_from_inside(m))
            && best.is_none_or(|b| t < b.1)
        {
            let point = Vec3::new(eye[0] + dir[0] * t, eye[1] + dir[1] * t, eye[2] + dir[2] * t);
            best = Some((i, t, interact_location(point, m.position)));
        }
    }
    Break(best)
}
