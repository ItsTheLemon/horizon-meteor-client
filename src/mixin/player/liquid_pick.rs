// LocalPlayerMixin.modifyPick (LiquidInteract): a ray that meets no block goes again and stops at fluids.
fn meteor_liquid_pick(game: &Game<'_>) -> ::core::ops::ControlFlow<Option<Hit>> {
    let settled = game.forced_hit.is_some() || game.tick_hit.get().is_some();
    if settled || !mod_meteor_client::modules::player::liquid_interact::active() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let Some((origin, dir)) = game.aim() else { return ::core::ops::ControlFlow::Continue(()) };
    let block_reach = game.block_interaction_range();
    let reach = block_reach.max(game.entity_interaction_range());
    if game.clip_targeting_ray(origin, dir, reach).is_some() {
        return ::core::ops::ControlFlow::Continue(());
    }
    ::core::ops::ControlFlow::Break(game.clip_ray_fluids(origin, dir, reach, true).filter(|hit| {
        let distance: [f64; 3] = std::array::from_fn(|i| hit.point[i] - origin[i]);
        distance.iter().map(|v| v * v).sum::<f64>() <= block_reach.powi(2)
    }))
}
