// `ArmRenderEvent`: the Arm group, between the hands' pose and `renderPlayerArm`'s transforms.
fn hand_arm(value: glam::Mat4, to_world: glam::Mat4) -> glam::Mat4 {
    let Some(c) = mod_meteor_client::modules::render::hand_view::config() else { return value };
    let [[x, y, z], scale, position] = c.arm;
    let arm = glam::Mat4::from_rotation_x(x.to_radians())
        * glam::Mat4::from_rotation_y(y.to_radians())
        * glam::Mat4::from_rotation_z(z.to_radians())
        * glam::Mat4::from_scale(glam::Vec3::from_array(scale))
        * glam::Mat4::from_translation(glam::Vec3::from_array(position));
    to_world * arm * to_world.inverse() * value
}
