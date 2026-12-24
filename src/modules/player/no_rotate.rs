//! `systems.modules.player.NoRotate`.
use crate::module::{Behaviour, Category, Info};

struct NoRotate;
impl Behaviour for NoRotate {}

pub fn register() {
    crate::modules::add(Info::new(Category::Player, "no-rotate", "Attempts to block rotations sent from server to client."), |_| NoRotate);
}

/// `ClientPacketListenerMixin.onHandleMovePlayer*` (`src/mixin/player/no_rotate*.rs`).
pub fn active() -> bool {
    crate::modules::is_active("no-rotate")
}
