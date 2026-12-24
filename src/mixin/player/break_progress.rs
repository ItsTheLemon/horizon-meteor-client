// MultiPlayerGameModeMixin.modifyBlockBreakingDelta (BreakDelay).
fn meteor_break_progress(value: f32, same: bool, start: bool) -> f32 {
    if same && !start && value >= 1.0 && mod_meteor_client::modules::player::break_delay::prevent_insta_break() {
        crate::game::remote::meteor_player::insta_break_prevented();
        return 0.0;
    }
    value
}
