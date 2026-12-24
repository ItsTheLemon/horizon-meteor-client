// Not a second tick after `motion_tick.rs`.
fn motion_ticked(value: bool) -> bool {
    let done = crate::game::remote::meteor_motion::take_ticked();
    value && !done
}
