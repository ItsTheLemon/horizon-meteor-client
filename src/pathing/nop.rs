//! `NopPathManager`.
use mod_api::ClientHost;

/// `BaritoneUtils.IS_AVAILABLE`.
pub const AVAILABLE: bool = false;

/// `BaritoneUtils.getPrefix()`.
pub fn prefix() -> String {
    String::new()
}
pub fn is_pathing(_: &dyn ClientHost) -> bool {
    false
}
pub fn pause() {}
pub fn resume() {}
pub fn stop(_: &dyn ClientHost) {}
pub fn move_to(_: &dyn ClientHost, _: [i32; 3], _ignore_y: bool) {}
pub fn move_in_direction(_: &dyn ClientHost, _yaw: f32) {}
pub fn mine(_: &dyn ClientHost, _: &[&str]) {}
pub fn follow_player(_: &dyn ClientHost, _name: &str) {}
pub fn follow_kind(_: &dyn ClientHost, _kind: &'static str) {}
pub fn target_yaw(_: &dyn ClientHost) -> f32 {
    0.0
}
pub fn send_chat(_: &dyn ClientHost, _: &str) -> bool {
    false
}
pub fn set_freecam(_: Option<[f64; 3]>) {}
pub fn scan(_: &dyn ClientHost, _: &[&str]) -> Vec<[i32; 3]> {
    Vec::new()
}
pub fn starscript(_: &crate::starscript::ValueMap) {}
