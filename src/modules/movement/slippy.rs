//! `systems.modules.movement.Slippy`.
use crate::module::{Behaviour, Category, Info};
use crate::settings::{ListOf, Setting, Settings, double, list};

crate::meteor_enum!(
    pub enum ListMode { Whitelist => "Whitelist", Blacklist => "Blacklist" }
);

#[derive(Clone)]
struct Set {
    friction: Setting<f64>,
    list_mode: Setting<ListMode>,
    ignored_blocks: Setting<Vec<String>>,
    allowed_blocks: Setting<Vec<String>>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let friction = sg_general.add(double("friction", "The base friction level.", 1.0).range(0.01, 1.10).slider(0.01, 1.10));
        let list_mode = sg_general.add(ListMode::setting("list-mode", "The mode to select blocks.", ListMode::Blacklist));
        let ignored_blocks = sg_general.add(list(ListOf::Block, "ignored-blocks", "Decide which blocks not to slip on", &[]).visible({ let list_mode = list_mode.clone(); move || list_mode.get() == ListMode::Blacklist }));
        let allowed_blocks = sg_general.add(list(ListOf::Block, "allowed-blocks", "Decide which blocks to slip on", &[]).visible({ let list_mode = list_mode.clone(); move || list_mode.get() == ListMode::Whitelist }));
        Set { friction, list_mode, ignored_blocks, allowed_blocks }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "slippy", "Changes the base friction level of blocks."), Slippy::new);
}

super::shared!("slippy");

// ---- behaviour
struct Slippy;

impl Slippy {
    fn new(settings: &Settings) -> Self {
        share(&Set::new(settings));
        Slippy
    }
}

impl Behaviour for Slippy {}

/// BlockMixin's `getFriction`, but for NoSlow's slime.
pub fn friction(block: &str) -> Option<f32> {
    let s = on()?;
    let mode = s.list_mode.get();
    let list = if mode == ListMode::Whitelist { &s.allowed_blocks } else { &s.ignored_blocks };
    // ListMode.allows
    let allows = list.get().iter().any(|b| b == block) == (mode == ListMode::Whitelist);
    allows.then(|| s.friction.get() as f32)
}
