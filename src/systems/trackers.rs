//! `utils.world.TickRate`, `utils.misc.CPSUtils` and the statistics the server last sent.
use mod_api::{ClientHost, Identifier};
use crate::utils::millis;
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Default)]
struct Clicks {
    clicks: i32,
    cps: i32,
    seconds: i32,
    last: i64,
}

thread_local! {
    static CLICKS: RefCell<Clicks> = RefCell::default();
    /// (statistic type, entry) -> count, by network id.
    static STATS: RefCell<HashMap<(i32, i32), i32>> = RefCell::default();
}

/// `handleAwardStats`: `mixin/render/entity_data.rs`.
pub fn award_stats(stats: &[(i32, i32, i32)]) {
    STATS.with_borrow_mut(|all| all.extend(stats.iter().map(|&(kind, entry, n)| ((kind, entry), n))));
}

pub fn game_joined() {
    STATS.take();
}

pub fn tick_rate(host: &dyn ClientHost) -> f32 {
    if host.local_player().is_none() {
        return 0.0;
    }
    crate::tick_rate::get()
}

pub fn time_since_last_tick() -> f32 {
    crate::tick_rate::since_last()
}

/// `CPSUtils.onTick`.
pub fn tick() {
    let now = millis();
    CLICKS.with_borrow_mut(|c| {
        if now - c.last >= 1000 {
            if c.cps == 0 {
                (c.clicks, c.seconds) = (0, 0);
            } else {
                c.last = now;
                c.seconds += 1;
                c.cps = 0;
            }
        }
    });
}

/// `CPSUtils.onAttack`: `mixin/start_attack.rs`.
pub fn attacked() {
    CLICKS.with_borrow_mut(|c| {
        c.clicks += 1;
        c.cps += 1;
    });
}

pub fn cps() -> i32 {
    CLICKS.with_borrow(|c| c.clicks / c.seconds.max(1))
}

/// `StatsCounter.getValue`: 0 until the server has sent it.
pub fn stat(host: &dyn ClientHost, kind: &str, registry: &str, id: &str) -> i32 {
    let network = |registry: &str, name: &str| host.registry_protocol_id(&Identifier::parse(registry).ok()?, &Identifier::parse(name).ok()?);
    let key = network("minecraft:stat_type", &format!("minecraft:{kind}")).zip(network(registry, id));
    key.and_then(|k| STATS.with_borrow(|s| s.get(&k).copied())).unwrap_or(0)
}
