// BetterBeacons has no upgrade button: it stands where nothing is.
fn meteor_beacon_upgrade() -> ::core::ops::ControlFlow<(f32, f32)> {
    if mod_meteor_client::modules::misc::better_beacons::is_active() {
        return ::core::ops::ControlFlow::Break((-1.0e6, -1.0e6));
    }
    ::core::ops::ControlFlow::Continue(())
}
