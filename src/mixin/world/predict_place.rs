// NoGhostBlocks: a placement waits for the server.
fn predict_place() -> ::core::ops::ControlFlow<()> {
    if mod_meteor_client::modules::world::no_ghost_blocks::placing() {
        ::core::ops::ControlFlow::Break(())
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
