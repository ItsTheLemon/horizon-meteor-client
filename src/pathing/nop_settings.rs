//! `NopPathManager.NopSettings`: no groups, so there is no tab, and wrappers nothing reads.
use super::Assume;
use mod_api::ClientHost;

pub fn init(_: &dyn ClientHost) {}
pub fn get(_: Assume) -> bool {
    false
}
pub fn set(_: Assume, _: bool) {}
pub fn save(_: &dyn ClientHost) {}
pub fn all() -> std::rc::Rc<crate::settings::Settings> {
    std::rc::Rc::default()
}
