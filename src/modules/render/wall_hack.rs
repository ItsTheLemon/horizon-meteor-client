//! `systems.modules.render.WallHack`: its settings. `native/terrain.rs` draws the blocks.
use super::terrain;
use crate::module::{Behaviour, Category, Info};
use crate::settings::{ListOf, Setting, Settings, boolean, int, list};
use std::cell::RefCell;

struct Values {
    opacity: Setting<i32>,
    blocks: Setting<Vec<String>>,
    occlude_chunks: Setting<bool>,
}

thread_local! {
    static VALUES: RefCell<Option<Values>> = const { RefCell::new(None) };
}

/// The settings while the module is on.
pub struct Want {
    pub blocks: Vec<String>,
    pub opacity: i32,
}

pub fn want() -> Option<Want> {
    if !active() {
        return None;
    }
    VALUES.with_borrow(|v| v.as_ref().map(|v| Want { blocks: v.blocks.get(), opacity: v.opacity.get() }))
}

fn active() -> bool {
    crate::modules::is_active("wall-hack")
}

struct WallHack;

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "wall-hack", "Makes blocks translucent."),
        |settings: &Settings| {
            let g = settings.default_group();
            let opacity = g.add(
                int("opacity", "The opacity for rendered blocks. [Official Horizon has no see-through terrain: anything below 255 hides them]", 0)
                    .min(0.0)
                    .max(255.0)
                    .slider_max(255)
                    .on_changed(|_| terrain::changed()),
            );
            let blocks = g.add(
                list(ListOf::Block, "blocks", "What blocks should be targeted for Wall Hack.", &[])
                    .on_changed(|_| terrain::changed()),
            );
            let occlude_chunks =
                g.add(boolean("occlude-chunks", "Whether caves should occlude underground (may look wonky when on).", false));
            VALUES.set(Some(Values { opacity, blocks, occlude_chunks }));
            WallHack
        },
    );
}

/// `ChunkOcclusionEvent`: cancelled unless `occlude-chunks`.
pub fn culls_nothing() -> bool {
    active() && VALUES.with_borrow(|v| v.as_ref().is_some_and(|v| !v.occlude_chunks.get()))
}

impl Behaviour for WallHack {
    fn widget(&self) -> Option<crate::gui::widget::VList> {
        terrain::shader_warning()
    }
}
