// The local player's tick, run by Meteor's copy (`native/motion.rs`) while a movement module is on;
// `motion_ticked.rs` then skips the game's own.
fn motion_tick(
    before: (bool, [f64; 3], [f64; 3]),
    game: &mut Game<'_>,
    keys: &Keys,
    window: i32,
    linear: bool,
    riding: bool,
    pushed: Vec3,
    glided: Option<bool>,
    entities: &Vec<horizon_core::geometry::Aabb>,
) -> (bool, [f64; 3], [f64; 3]) {
    if game.sleeping.is_none() && !riding && !linear {
        crate::game::remote::meteor_motion::own_tick(game, keys, window, pushed, glided, entities);
    }
    before
}
