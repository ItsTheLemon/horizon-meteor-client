//! `systems.modules.player.LiquidInteract`.
use crate::module::{Behaviour, Category, Info};

struct LiquidInteract;
impl Behaviour for LiquidInteract {}

pub fn register() {
    crate::modules::add(Info::new(Category::Player, "liquid-interact", "Allows you to interact with liquids."), |_| LiquidInteract);
}

/// Whether a crosshair ray that met nothing goes again and stops at fluids (`LocalPlayerMixin.modifyPick`).
pub fn active() -> bool {
    crate::modules::is_active("liquid-interact")
}
