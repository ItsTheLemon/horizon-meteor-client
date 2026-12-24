// BetterBeacons' primary effects are there at every level.
fn meteor_beacon_any(value: bool) -> bool {
    value || mod_meteor_client::modules::misc::better_beacons::is_active()
}
