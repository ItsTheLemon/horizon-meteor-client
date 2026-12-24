fn meteor_auto_respawn(game: &mut Game<'_>, screen: &crate::game::Screen) -> ::core::ops::ControlFlow<()> {
    if *screen != crate::game::Screen::Dead {
        return ::core::ops::ControlFlow::Continue(());
    }
    crate::game::remote::meteor_player::death_screen(game)
}
