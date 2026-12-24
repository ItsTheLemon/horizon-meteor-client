//! `systems.hud.elements` and what they draw with.
mod active_modules;
mod armor;
mod combat;
mod compass;
mod hole;
pub mod inventory;
mod item;
pub mod keyboard;
mod lag_notifier;
pub mod map;
mod module_infos;
mod player_model;
mod player_radar;
mod potion_timers;
pub mod renderer;
pub mod text;

use crate::settings::Setting;
use crate::systems::hud::{Info, Late, Place};
use mod_api::{ClientHost, ItemStack};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// `Hud.init`'s registrations.
pub fn infos() -> Vec<Info> {
    vec![
        text::info(),
        item::info(),
        inventory::info(),
        compass::info(),
        armor::info(),
        hole::info(),
        player_model::info(),
        active_modules::info(),
        lag_notifier::info(),
        player_radar::info(),
        module_infos::info(),
        potion_timers::info(),
        combat::info(),
        map::info(),
        keyboard::info(),
    ]
}

/// `calculateSize()` of the elements whose size is `size` times their scale, which is the
/// setting's default when it is not custom.
fn sized(
    calc: &Late,
    place: &Rc<Place>,
    custom: &Setting<bool>,
    scale: &Setting<f64>,
    size: impl Fn() -> [f64; 2] + 'static,
) {
    let (place, custom, scale) = (place.clone(), custom.clone(), scale.clone());
    calc.set(move || {
        let s = if custom.get() { scale.get() } else { *scale.default_value() };
        let [w, h] = size();
        place.set_size(w * s, h * s);
    });
    calc.call();
}

/// `DisplayItemUtils.toStack`.
fn display(host: &dyn ClientHost, id: &str) -> Option<ItemStack> {
    ItemStack::new(crate::inv::key(host, id)?, 1)
}

thread_local! {
    /// `ClientLevel.destructionProgress`: who breaks what, how far, and when that was last said.
    static DESTRUCTION: RefCell<HashMap<i32, ([i32; 3], i32, u32)>> = RefCell::default();
    static TICKS: Cell<u32> = const { Cell::new(0) };
}

/// `client_break_progress`.
pub fn note_destruction(breaker: i32, pos: [i32; 3], progress: i32) {
    DESTRUCTION.with_borrow_mut(|d| {
        if (0..10).contains(&progress) {
            d.insert(breaker, (pos, progress, TICKS.get()));
        } else {
            d.remove(&breaker);
        }
    });
}

/// The furthest progress on a block.
fn destruction_at(pos: [i32; 3]) -> Option<i32> {
    DESTRUCTION.with_borrow(|d| d.values().filter(|v| v.0 == pos).map(|v| v.1).max())
}

pub fn tick(host: &dyn ClientHost) {
    let now = TICKS.get().wrapping_add(1);
    TICKS.set(now);
    if host.local_player().is_none() {
        DESTRUCTION.with_borrow_mut(HashMap::clear);
        map::forget();
    } else if now % 20 == 0 {
        // `ClientLevel` drops what it has not heard of for 400 ticks
        DESTRUCTION.with_borrow_mut(|d| d.retain(|_, v| now.wrapping_sub(v.2) <= 400));
    }
    keyboard::tick(host);
}

static UPRIGHT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `f` draws entities without the tilt toward the point they look at: `HudRenderer.entity` turns
/// only the entity itself.
pub fn upright(f: impl FnOnce()) {
    UPRIGHT.store(true, std::sync::atomic::Ordering::Relaxed);
    f();
    UPRIGHT.store(false, std::sync::atomic::Ordering::Relaxed);
}

/// Called by `mixin/render/hud_entity.rs`.
pub fn is_upright() -> bool {
    UPRIGHT.load(std::sync::atomic::Ordering::Relaxed)
}
