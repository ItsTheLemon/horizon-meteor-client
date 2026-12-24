//! `utils.world.TickRate`: the server's ticks per second, from its time packets.
use std::cell::RefCell;
use std::time::Instant;

#[derive(Default)]
struct State {
    rates: [f32; 20],
    next: usize,
    last: Option<Instant>,
    joined: Option<Instant>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// `ClientboundSetTimePacket`.
pub fn time_packet() {
    STATE.with_borrow_mut(|s| {
        let now = Instant::now();
        // whole milliseconds, as System.currentTimeMillis gives them
        let elapsed = s.last.map_or(f32::MAX, |l| now.duration_since(l).as_millis() as f32 / 1000.0);
        s.rates[s.next] = (20.0 / elapsed).clamp(0.0, 20.0);
        s.next = (s.next + 1) % s.rates.len();
        s.last = Some(now);
    });
}

pub(crate) fn joined() {
    let now = Some(Instant::now());
    STATE.set(State { rates: [0.0; 20], next: 0, last: now, joined: now });
}

fn just_joined(s: &State) -> bool {
    s.joined.is_none_or(|j| j.elapsed().as_millis() < 4000)
}

/// `getTickRate()`: 20 for the first four seconds, then the mean of the last 20.
pub fn get() -> f32 {
    STATE.with_borrow(|s| {
        if just_joined(s) {
            return 20.0;
        }
        let seen: Vec<f32> = s.rates.iter().copied().filter(|r| *r > 0.0).collect();
        seen.iter().sum::<f32>() / seen.len() as f32
    })
}

/// `getTimeSinceLastTick()`, in seconds.
pub fn since_last() -> f32 {
    STATE.with_borrow(|s| if just_joined(s) { 0.0 } else { s.last.map_or(0.0, |l| l.elapsed().as_millis() as f32 / 1000.0) })
}
