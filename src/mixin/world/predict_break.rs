// NoGhostBlocks: the break's sound and particles, without removing the block.
fn predict_break(game: &mut Game<'_>, pos: [i32; 3], state: horizon_world::registry::BlockStateId) -> ::core::ops::ControlFlow<()> {
    if !mod_meteor_client::modules::world::no_ghost_blocks::breaking() {
        return ::core::ops::ControlFlow::Continue(());
    }
    game.play_break_sound(pos, state);
    game.destroy_particles(pos, state);
    game.mining = None;
    ::core::ops::ControlFlow::Break(())
}
