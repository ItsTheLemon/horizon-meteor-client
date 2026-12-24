// ESP's Shader and Wireframe modes: the vertices of an entity whose outline is one of ESP's keys.
fn esp_outline(game: &Game<'_>, vertices: &[Vertex], rgb: u32) -> ::core::ops::ControlFlow<()> {
    if crate::game::remote::meteor_esp::mark(game, vertices, rgb) {
        return ::core::ops::ControlFlow::Break(());
    }
    ::core::ops::ControlFlow::Continue(())
}
