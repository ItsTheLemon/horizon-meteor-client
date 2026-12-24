//! movement modules: one file per module, registered here in `Modules.initMovement()`'s order.

/// `on()`: the module's settings while it is on, for the mixins and modules that ask it something from
/// inside another event (its own behaviour may be busy then).
macro_rules! shared {
    ($name:literal) => {
        thread_local! {
            static SET: std::cell::RefCell<Option<Set>> = const { std::cell::RefCell::new(None) };
        }
        pub(crate) fn on() -> Option<Set> {
            if super::is_on($name) { SET.with_borrow(Clone::clone) } else { None }
        }
        fn share(s: &Set) {
            SET.set(Some(s.clone()));
        }
    };
}
use shared;

pub mod air_jump;
pub mod anchor;
pub mod anti_void;
pub mod auto_jump;
pub mod auto_walk;
pub mod auto_wasp;
pub mod blink;
pub mod click_tp;
pub mod elytra_boost;
pub mod elytra_fly;
pub mod entity_control;
pub mod fast_climb;
pub mod flight;
pub mod guimove;
pub mod high_jump;
pub mod jesus;
pub mod long_jump;
pub mod no_fall;
pub mod no_slow;
pub mod parkour;
pub mod reverse_step;
pub mod safe_walk;
pub mod scaffold;
pub mod slippy;
pub mod sneak;
pub mod speed;
pub mod spider;
pub mod sprint;
pub mod step;
pub mod trident_boost;
pub mod velocity;

/// `Modules.get().isActive(..)`.
pub fn is_on(name: &str) -> bool {
    crate::modules::get(name).is_some_and(|m| m.is_active())
}

pub fn register() {
    air_jump::register();
    anchor::register();
    anti_void::register();
    auto_jump::register();
    auto_walk::register();
    auto_wasp::register();
    blink::register();
    click_tp::register();
    elytra_boost::register();
    elytra_fly::register();
    entity_control::register();
    fast_climb::register();
    flight::register();
    guimove::register();
    high_jump::register();
    jesus::register();
    long_jump::register();
    no_fall::register();
    no_slow::register();
    parkour::register();
    reverse_step::register();
    safe_walk::register();
    scaffold::register();
    slippy::register();
    sneak::register();
    speed::register();
    spider::register();
    sprint::register();
    step::register();
    trident_boost::register();
    velocity::register();
}
