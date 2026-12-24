// NoRender's hidden block entities and those Xray covers are left out of every list the renderer draws from.
fn no_block_entities(game: &Game<'_>, pos: [i32; 3], state: u32) -> ::core::ops::ControlFlow<bool> {
    if game.res.facts().states.get(state as usize).is_some_and(|f| mod_meteor_client::modules::render::no_render::hides_block_entity(&f.name))
        || crate::game::remote::meteor_terrain::entity_hidden(game, pos, state)
    {
        ::core::ops::ControlFlow::Break(false)
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
