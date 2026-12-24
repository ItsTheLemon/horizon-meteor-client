// `HeldItemRendererEvent`: the hand's group, on the pose the item is submitted with.
fn hand_item(m: &mut glam::Mat4, game: &Game<'_>, left: bool, to_world: glam::Mat4) {
    let Some(c) = mod_meteor_client::modules::render::hand_view::config() else { return };
    let bob = mod_meteor_client::modules::render::hand_view::BOB.replace(0.0);
    if bob != 0.0 {
        *m = to_world * glam::Mat4::from_translation(glam::Vec3::new(0.0, bob, 0.0)) * to_world.inverse() * *m;
    }
    if let Some((yaw, pitch)) = c.server {
        *m *= glam::Mat4::from_rotation_x((game.pitch - pitch).to_radians())
            * glam::Mat4::from_rotation_y((game.yaw - yaw).to_radians());
    }
    let off = left != game.settings.main_hand_left;
    let [[x, y, z], scale, position] = if off { c.off } else { c.main };
    *m *= glam::Mat4::from_rotation_x(x.to_radians())
        * glam::Mat4::from_rotation_y(y.to_radians())
        * glam::Mat4::from_rotation_z(z.to_radians())
        * glam::Mat4::from_scale(glam::Vec3::from_array(scale))
        * glam::Mat4::from_translation(glam::Vec3::from_array(position));
}
