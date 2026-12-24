// `BeaconScreenMixin.changeButtons`: every effect twice, as primary and as secondary.
fn meteor_beacon_buttons() -> ::core::ops::ControlFlow<Vec<(usize, f32, f32, bool)>> {
    if !mod_meteor_client::modules::misc::better_beacons::is_active() {
        return ::core::ops::ControlFlow::Continue(());
    }
    let mut out = Vec::new();
    for x in 0..3 {
        for y in 0..2 {
            let (left, top) = (x as f32 * 25.0, y as f32 * 25.0 + 32.0);
            out.push((x * 2 + y, left + 27.0, top, true));
            out.push((x * 2 + y, left + 133.0, top, false));
        }
    }
    ::core::ops::ControlFlow::Break(out)
}
