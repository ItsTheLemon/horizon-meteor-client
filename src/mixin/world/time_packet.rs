// `TimeChanger.onPacketReceive`: a time packet moves the game time only.
fn time_packet(game: &mut Game<'_>, packet: &C) -> ::core::ops::ControlFlow<Result<()>> {
    // The first packet of a world is let through: it brings the clock there is to set.
    if let C::SetTime(p) = packet
        && mod_meteor_client::modules::render::time_changer::active()
        && game.remote.as_ref().is_some_and(|r| r.default_clock.is_some_and(|id| r.clocks.contains_key(&id)))
    {
        mod_meteor_client::interact::time_packet();
        game.world.game_time = p.game_time;
        game.remote_clock_tick();
        if let Some(remote) = game.remote.as_ref()
            && let Some(state) = p.clocks.iter().find(|c| Some(c.clock) == remote.default_clock)
        {
            mod_meteor_client::modules::render::time_changer::note_server_time(state.total_ticks);
        }
        return ::core::ops::ControlFlow::Break(Ok(()));
    }
    // WeatherChanger.onPacketReceive: start, stop, rain level and thunder level changes.
    if let C::GameEvent(p) = packet
        && matches!(p.event, 1 | 2 | 7 | 8)
        && mod_meteor_client::modules::render::weather_changer::active()
    {
        if matches!(p.event, 7 | 8) {
            mod_meteor_client::modules::render::weather_changer::note_server_level(p.event == 8, p.param);
        }
        return ::core::ops::ControlFlow::Break(Ok(()));
    }
    ::core::ops::ControlFlow::Continue(())
}
