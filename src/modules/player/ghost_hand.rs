//! `systems.modules.player.GhostHand`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::{interact, motion, place, player_ops};
use mod_api::{ClientHost, ClipBlock, ClipFluid, HostBlockStates};

struct GhostHand;

pub fn register() {
    crate::modules::add(Info::new(Category::Player, "ghost-hand", "Opens containers through walls."), |_| GhostHand);
}

fn has_block_entity(host: &dyn ClientHost, pos: [i32; 3]) -> bool {
    host.client_session()
        .client_level()
        .and_then(|l| l.block_state(host, pos))
        .and_then(|s| host.block_states().has_block_entity(s))
        .unwrap_or(false)
}

impl Behaviour for GhostHand {
    fn item_use(&mut self, _: &Module, host: &dyn ClientHost, eye: [f64; 3], look: [f64; 3]) -> bool {
        if !player_ops::key_down("key.use") || motion::body().is_none_or(|p| p.shift) {
            return false;
        }
        let reach = interact::block_reach(host);
        let end: [f64; 3] = std::array::from_fn(|i| eye[i] + look[i] * reach);
        let Some(level) = host.client_session().client_level() else { return false };
        let hit = level
            .clip(host, eye, end, ClipBlock::Outline, ClipFluid::None)
            .filter(|h| !h.miss)
            .map_or(end, |h| h.location);
        // `BlockPos.containing` of the hit point, which on a far face is the block before it
        if has_block_entity(host, hit.map(|c| c.floor() as i32)) {
            return false;
        }
        let mut seen: Vec<[i32; 3]> = Vec::new();
        let mut i = 1;
        while f64::from(i) < reach * 10.0 {
            let pos: [i32; 3] = std::array::from_fn(|a| (eye[a] + look[a] * 0.1 * f64::from(i)).floor() as i32);
            i += 1;
            if seen.contains(&pos) {
                continue;
            }
            seen.push(pos);
            if has_block_entity(host, pos) {
                let center = pos.map(|c| f64::from(c) + 0.5);
                if [false, true].into_iter().any(|offhand| place::interact(pos, [0, 1, 0], center, offhand, true)) {
                    return true;
                }
            }
        }
        false
    }
}
