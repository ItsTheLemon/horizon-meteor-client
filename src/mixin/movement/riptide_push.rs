// TridentItemMixin: the push of `releaseUsing`.
fn riptide_push(pitch: f32, yaw: f32, strength: f32, operation: impl FnOnce(f32, f32, f32) -> Vec3) -> Vec3 {
    let boost = mod_meteor_client::motion::riptide_boost();
    let push = operation(pitch, yaw, strength);
    Vec3::new(push.x * boost, push.y * boost, push.z * boost)
}
