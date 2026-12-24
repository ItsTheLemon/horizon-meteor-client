//! The `pause-auras` part `AutoEat` and `AutoGap` share: `AURAS` and `wasAura`.
use mod_api::ClientHost;

const AURAS: [&str; 4] = ["kill-aura", "crystal-aura", "anchor-aura", "bed-aura"];

/// Switches the active auras off; what it returns goes to [`resume`].
pub fn pause(host: &mut dyn ClientHost) -> Vec<&'static str> {
    let mut was = Vec::new();
    for name in AURAS {
        let Some(m) = crate::modules::get(name) else { continue };
        if m.is_active() {
            was.push(name);
            crate::modules::toggle(&m, host);
        }
    }
    was
}

pub fn resume(host: &mut dyn ClientHost, was: &[&'static str]) {
    for name in was {
        if let Some(m) = crate::modules::get(name) {
            crate::modules::enable(&m, host);
        }
    }
}
