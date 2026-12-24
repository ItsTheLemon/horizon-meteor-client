//! `systems.modules.player.Portals`.
use crate::module::{Behaviour, Category, Info};

struct Portals;
impl Behaviour for Portals {}

pub fn register() {
    crate::modules::add(Info::new(Category::Player, "portals", "Allows you to use GUIs normally while in a Nether Portal."), |_| Portals);
}

/// Whether a portal closes no screen (`LocalPlayerMixin`, `src/mixin/player/portals.rs`).
pub fn active() -> bool {
    crate::modules::is_active("portals")
}
