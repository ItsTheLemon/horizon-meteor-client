// Chams, PopChams and the outlines work on what the call that draws the entities leaves
// (`native/chams.rs`, `native/esp.rs`). What NoRender hides is already gone (`native/hidden.rs`).
fn no_entities(
    game: &mut Game<'_>,
    camera: glam::DVec3,
    alpha: f64,
    view: Option<&horizon_client::gfx::JoinedFrusta>,
    out: &mut Vec<horizon_client_render::render_geometry::Vertex>,
    additive: &mut Vec<horizon_client_render::render_geometry::Vertex>,
    operation: impl FnOnce(&mut Game<'_>, glam::DVec3, f64, Option<&horizon_client::gfx::JoinedFrusta>, &mut Vec<horizon_client_render::render_geometry::Vertex>, &mut Vec<horizon_client_render::render_geometry::Vertex>) -> (),
) {
    let scaled = crate::game::remote::meteor_chams::before(game);
    let start = out.len();
    crate::game::remote::meteor_esp::before(game, camera);
    operation(game, camera, alpha, view, out, additive);
    crate::game::remote::meteor_chams::after(game, camera, scaled, start, out);
    crate::game::remote::meteor_esp::after(game, camera, start, out);
}
