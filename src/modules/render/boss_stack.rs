//! `systems.modules.render.BossStack`. Names and stacking are applied to the bar list the HUD
//! draws (`mixin/render/boss_bars.rs`), the spacing per bar.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, double};
use mod_api::ClientHost;

thread_local! {
    static STATE: std::cell::Cell<Option<(bool, bool, i32)>> = const { std::cell::Cell::new(None) };
}

/// `(hide_name, stack)` while the module is on.
pub fn config() -> Option<(bool, bool)> {
    STATE.get().map(|s| (s.0, s.1))
}

pub fn spacing() -> Option<i32> {
    STATE.get().map(|s| s.2)
}

struct BossStack {
    stack: Setting<bool>,
    hide_name: Setting<bool>,
    spacing: Setting<f64>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "boss-stack", "Stacks boss bars to make your HUD less cluttered."),
        BossStack::new,
    );
}

impl BossStack {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        BossStack {
            stack: g.add(boolean("stack", "Stacks boss bars and adds a counter to the text.", true)),
            hide_name: g.add(boolean("hide-name", "Hides the names of boss bars.", false)),
            spacing: g.add(double("bar-spacing", "The spacing reduction between each boss bar.", 10.0).min(0)),
        }
    }

    fn publish(&self) {
        STATE.set(Some((self.hide_name.get(), self.stack.get(), self.spacing.get() as i32)));
    }
}

impl Behaviour for BossStack {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.publish();
    }

    fn tick_post(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.publish();
    }

    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        STATE.set(None);
    }
}
