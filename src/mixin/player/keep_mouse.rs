fn meteor_keep_mouse(capture: bool) -> ::core::ops::ControlFlow<()> {
    if !capture && mod_meteor_client::modules::player::auto_respawn::keep_mouse() {
        return ::core::ops::ControlFlow::Break(());
    }
    ::core::ops::ControlFlow::Continue(())
}
