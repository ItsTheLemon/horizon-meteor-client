//! `systems.modules.combat.AutoTotem`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, int};
use crate::{inv, player, utils};
use mod_api::ClientHost;
use std::cell::Cell;

pub const TOTEM: &str = "minecraft:totem_of_undying";

crate::meteor_enum! {
    pub enum Mode { Smart => "Smart", Strict => "Strict" }
}

struct AutoTotem {
    mode: Setting<Mode>,
    delay: Setting<i32>,
    health: Setting<i32>,
    elytra: Setting<bool>,
    fall: Setting<bool>,
    explosion: Setting<bool>,
    totems: u32,
    ticks: i32,
}

thread_local! {
    static LOCKED: Cell<bool> = const { Cell::new(false) };
}

/// `isLocked()`.
pub fn is_locked() -> bool {
    crate::modules::is_active("auto-totem") && LOCKED.get()
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "auto-totem", "Automatically equips a totem in your offhand."),
        AutoTotem::new,
    );
}

impl AutoTotem {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let mode =
            g.add(Mode::setting("mode", "Determines when to hold a totem, strict will always hold.", Mode::Smart));
        let smart = {
            let mode = mode.clone();
            move || mode.get() == Mode::Smart
        };
        AutoTotem {
            delay: g.add(int("delay", "The ticks between slot movements.", 0).min(0)),
            health: g.add(
                int("health", "The health to hold a totem at.", 10).range(0, 36).slider_max(36).visible(smart.clone()),
            ),
            elytra: g.add(
                boolean("elytra", "Will always hold a totem when flying with elytra.", true).visible(smart.clone()),
            ),
            fall: g.add(
                boolean("fall", "Will hold a totem when fall damage could kill you.", true).visible(smart.clone()),
            ),
            explosion: g.add(
                boolean("explosion", "Will hold a totem when explosion damage could kill you.", true).visible(smart),
            ),
            mode,
            totems: 0,
            ticks: 0,
        }
    }
}

fn lock(locked: bool) {
    LOCKED.set(locked);
    inv::set_offhand_locked(locked);
}

impl Behaviour for AutoTotem {
    // `isLocked()` is false while the module is off, and `locked` is kept
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        inv::set_offhand_locked(LOCKED.get());
    }

    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        inv::set_offhand_locked(false);
    }

    fn tick_priorities(&self) -> &'static [i32] {
        &[200]
    }

    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let result = inv::find_item(host, &[TOTEM]);
        self.totems = result.count;
        if self.totems == 0 {
            lock(false);
        } else if self.ticks >= self.delay.get() {
            let reductions = player::possible_health_reductions(host, self.explosion.get(), self.fall.get());
            let low = player::total_health(host) - reductions <= self.health.get() as f32;
            let ely = self.elytra.get()
                && inv::is(host, inv::stack(host, 38).as_ref(), "minecraft:elytra")
                && host.local_is_fall_flying();
            let locked = self.mode.get() == Mode::Strict || low || ely;
            lock(locked);
            if locked && !inv::is(host, inv::off_hand(host).as_ref(), TOTEM) {
                inv::move_(host, result.slot, inv::OFFHAND);
            }
            self.ticks = 0;
            return;
        }
        self.ticks += 1;
    }

    fn entity_event(&mut self, _: &Module, host: &mut dyn ClientHost, id: u32, event: i8) {
        if event == 35 && utils::me(host).is_some_and(|e| e.id() == id) {
            self.ticks = 0;
        }
    }

    fn info_string(&self) -> Option<String> {
        Some(self.totems.to_string())
    }
}
