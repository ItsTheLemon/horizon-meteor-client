// Chams' hand: the arm's colour and texture.
fn chams_arm(value: (), game: &Game<'_>, out: &mut Vec<horizon_client_render::render_geometry::Vertex>) {
    crate::game::remote::meteor_chams::paint_arm(game, out);
    value
}
