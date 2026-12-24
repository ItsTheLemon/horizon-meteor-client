// Chams' hand: where the arm's own vertices begin.
fn chams_arm_start(out: &[horizon_client_render::render_geometry::Vertex]) {
    crate::game::remote::meteor_chams::arm_start(out.len());
}
