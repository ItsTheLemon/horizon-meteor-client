// `LocalPlayer.isShiftKeyDown`: the key itself, whatever the server was told.
fn motion_shift_down(value: bool) -> bool {
    mod_meteor_client::keys::shift_down(value)
}
