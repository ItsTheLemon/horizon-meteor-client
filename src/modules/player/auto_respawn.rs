//! `systems.modules.player.AutoRespawn`. Vanilla asks for the death screen once per death; Horizon
//! asks with the health packet and again with the combat packet, so the second is only refused.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::Settings;
use mod_api::ClientHost;
use std::cell::{Cell, RefCell};

struct AutoRespawn;

#[derive(Clone, Copy, PartialEq)]
enum Death {
    None,
    /// Respawned; the old body's health may not have arrived yet.
    Asked(u8),
    /// Respawned, and the health was seen at 0.
    Dead,
}

/// What the game does with a request for the death screen.
#[derive(Clone, Copy, PartialEq)]
pub enum Answer {
    Open,
    Respawn,
    Refuse,
}

thread_local! {
    static DEATH: Cell<Death> = const { Cell::new(Death::None) };
    static KEEP_MOUSE: Cell<bool> = const { Cell::new(false) };
    static AT: RefCell<Option<([f64; 3], String, String)>> = const { RefCell::new(None) };
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "auto-respawn", "Automatically respawns after death."),
        |_: &Settings| AutoRespawn,
    );
}

/// `OpenScreenEvent` with a `DeathScreen` (mixin `auto_respawn`).
pub fn death_screen(at: [f64; 3], level: &str) -> Answer {
    if !crate::modules::is_active("auto-respawn") {
        return Answer::Open;
    }
    // The screen never opens, so the mouse stays grabbed.
    KEEP_MOUSE.set(true);
    if DEATH.get() != Death::None {
        return Answer::Refuse;
    }
    DEATH.set(Death::Asked(0));
    AT.set(Some((at, level.to_string(), crate::modules::render::waypoints::clock())));
    Answer::Respawn
}

/// The mouse release that follows a death screen (mixin `keep_mouse`).
pub fn keep_mouse() -> bool {
    KEEP_MOUSE.replace(false)
}

/// Every tick, on or off: `addDeath` for the last death, and the next death is a new one.
pub fn tick(host: &mut dyn ClientHost) {
    KEEP_MOUSE.set(false);
    if let Some((at, level, time)) = AT.take() {
        crate::modules::render::waypoints::add_death(host, at, crate::systems::waypoints::dimension_of(Some(&level)), &time);
    }
    let alive = crate::utils::player_entity(&*host).and_then(|p| crate::mobs::health(&*host, p)).is_none_or(|h| h > 0.0);
    DEATH.set(match DEATH.get() {
        Death::None => Death::None,
        Death::Asked(_) if !alive => Death::Dead,
        Death::Asked(20..) => Death::None,
        Death::Asked(ticks) => Death::Asked(ticks + 1),
        Death::Dead if alive => Death::None,
        Death::Dead => Death::Dead,
    });
}

impl Behaviour for AutoRespawn {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        DEATH.set(Death::None);
    }
}
