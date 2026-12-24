//! `systems.modules.movement.NoSlow`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::modules::world::timer;
use crate::motion::{Me, me};
use crate::settings::{Setting, Settings, boolean, double};
use mod_api::ClientHost;

crate::meteor_enum!(
    pub enum WebMode { Vanilla => "Vanilla", Timer => "Timer", None => "None" }
);

#[derive(Clone)]
struct Set {
    items: Setting<bool>,
    web: Setting<WebMode>,
    web_timer: Setting<f64>,
    honey_block: Setting<bool>,
    soul_sand: Setting<bool>,
    slime_block: Setting<bool>,
    berry_bush: Setting<bool>,
    air_strict: Setting<bool>,
    fluid_drag: Setting<bool>,
    sneaking: Setting<bool>,
    hunger: Setting<bool>,
    slowness: Setting<bool>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let items = sg_general.add(boolean("items", "Whether or not using items will slow you.", true));
        let web = sg_general.add(WebMode::setting("web", "Whether or not cobwebs will not slow you down.", WebMode::Vanilla));
        let web_timer = sg_general.add(double("web-timer", "The timer value for WebMode Timer.", 10.0).min(1).slider_min(1).visible({ let web = web.clone(); move || web.get() == WebMode::Timer }));
        let honey_block = sg_general.add(boolean("honey-block", "Whether or not honey blocks will not slow you down.", true));
        let soul_sand = sg_general.add(boolean("soul-sand", "Whether or not soul sand will not slow you down.", true));
        let slime_block = sg_general.add(boolean("slime-block", "Whether or not slime blocks will not slow you down.", true));
        let berry_bush = sg_general.add(boolean("berry-bush", "Whether or not berry bushes will not slow you down.", true));
        let air_strict = sg_general.add(boolean("air-strict", "Will attempt to bypass anti-cheats like 2b2t's. Only works while in air.", false));
        let fluid_drag = sg_general.add(boolean("fluid-drag", "Whether or not fluid drag will not slow you down.", false));
        let sneaking = sg_general.add(boolean("sneaking", "Whether or not sneaking will not slow you down.", false));
        let hunger = sg_general.add(boolean("hunger", "Whether or not hunger will not slow you down.", false));
        let slowness = sg_general.add(boolean("slowness", "Whether or not slowness will not slow you down.", false));
        Set { items, web, web_timer, honey_block, soul_sand, slime_block, berry_bush, air_strict, fluid_drag, sneaking, hunger, slowness }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "no-slow", "Allows you to move normally when using objects that will slow you."), NoSlow::new);
}

super::shared!("no-slow");

// ---- behaviour
struct NoSlow {
    s: Set,
    has_timer_override: bool,
}

impl NoSlow {
    fn new(settings: &Settings) -> Self {
        let s = Set::new(settings);
        share(&s);
        NoSlow { s, has_timer_override: false }
    }
    fn reset_timer(&mut self) {
        if std::mem::take(&mut self.has_timer_override) {
            timer::set_override(timer::OFF);
        }
    }
}

// What the mixins ask.
pub fn air_strict() -> bool {
    on().is_some_and(|s| s.air_strict.get()) && crate::motion::body().is_some_and(|p| p.using_item)
}
pub fn items() -> bool {
    on().is_some_and(|s| s.items.get())
}
pub fn honey_block() -> bool {
    on().is_some_and(|s| s.honey_block.get())
}
pub fn soul_sand() -> bool {
    on().is_some_and(|s| s.soul_sand.get())
}
pub fn slime_block() -> bool {
    on().is_some_and(|s| s.slime_block.get())
}
pub fn cobweb() -> bool {
    on().is_some_and(|s| s.web.get() == WebMode::Vanilla)
}
pub fn berry_bush() -> bool {
    on().is_some_and(|s| s.berry_bush.get())
}
pub fn fluid_drag() -> bool {
    on().is_some_and(|s| s.fluid_drag.get())
}
pub fn sneaking() -> bool {
    on().is_some_and(|s| s.sneaking.get())
}
pub fn hunger() -> bool {
    on().is_some_and(|s| s.hunger.get())
}
pub fn slowness() -> bool {
    on().is_some_and(|s| s.slowness.get())
}

impl Behaviour for NoSlow {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.has_timer_override = false;
    }
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.reset_timer();
    }
    fn tick_pre(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let in_web = |me: Me| {
            let p = me.body();
            !p.on_ground && me.block(p.block_pos()) == "minecraft:cobweb"
        };
        if self.s.web.get() == WebMode::Timer && me().is_some_and(in_web) {
            self.has_timer_override = true;
            timer::set_override(self.s.web_timer.get());
        } else {
            self.reset_timer();
        }
    }
}
