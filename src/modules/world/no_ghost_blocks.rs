//! `systems.modules.world.NoGhostBlocks`: on a server, this client doesn't predict its own
//! breaks and placements (`mixin/world/predict_break.rs`, `predict_place.rs`). The place
//! sound, which the prediction plays, is left to the server's update.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean};
use mod_api::ClientHost;
use std::sync::atomic::{AtomicBool, Ordering};

static BREAKING: AtomicBool = AtomicBool::new(false);
static PLACING: AtomicBool = AtomicBool::new(false);

pub fn breaking() -> bool {
    BREAKING.load(Ordering::Relaxed)
}

pub fn placing() -> bool {
    PLACING.load(Ordering::Relaxed)
}

struct NoGhostBlocks {
    breaking: Setting<bool>,
    placing: Setting<bool>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::World, "no-ghost-blocks", "Attempts to prevent ghost blocks arising."),
        |settings: &Settings| {
            let g = settings.default_group();
            NoGhostBlocks {
                breaking: g.add(boolean("breaking", "Whether to apply for block breaking actions.", true)),
                placing: g.add(boolean("placing", "Whether to apply for block placement actions.", true)),
            }
        },
    );
}

impl NoGhostBlocks {
    fn publish(&self) {
        // Java leaves breaking alone on a local server.
        BREAKING.store(self.breaking.get() && !crate::interact::local_server(), Ordering::Relaxed);
        PLACING.store(self.placing.get(), Ordering::Relaxed);
    }
}

impl Behaviour for NoGhostBlocks {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.publish();
    }

    fn tick_post(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.publish();
    }

    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        BREAKING.store(false, Ordering::Relaxed);
        PLACING.store(false, Ordering::Relaxed);
    }
}
