//! `systems.modules.world.BuildHeight`. The packet is changed where the client builds it
//! (`mixin/world/use_item_on.rs`).
use crate::module::{Behaviour, Category, Info, Module};
use mod_api::ClientHost;
use std::sync::atomic::{AtomicI32, Ordering};

static HEIGHT: AtomicI32 = AtomicI32::new(i32::MAX);

/// `mc.level.getHeight()` while the module is on.
pub fn height() -> Option<i32> {
    Some(HEIGHT.load(Ordering::Relaxed)).filter(|h| *h != i32::MAX)
}

struct BuildHeight;

pub fn register() {
    crate::modules::add(
        Info::new(Category::World, "build-height", "Allows you to interact with objects at the build limit."),
        |_| BuildHeight,
    );
}

impl Behaviour for BuildHeight {
    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let height = host.client_session().client_level().and_then(|l| l.height(host)).map_or(i32::MAX, |(_, h)| h);
        HEIGHT.store(height, Ordering::Relaxed);
    }

    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        HEIGHT.store(i32::MAX, Ordering::Relaxed);
    }
}
