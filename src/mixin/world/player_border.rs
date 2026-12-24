// Collisions' `ignore-border`.
fn meteor_player_border(game: &mut Game<'_>) -> ::core::ops::ControlFlow<()> {
    if !mod_meteor_client::modules::world::collisions::shapes().is_some_and(|s| s.ignore_border) {
        return ::core::ops::ControlFlow::Continue(());
    }
    if let Some(p) = game.player.as_mut() {
        p.border = None;
    }
    ::core::ops::ControlFlow::Break(())
}
