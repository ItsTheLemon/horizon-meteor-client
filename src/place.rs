//! `BlockUtils.canPlace`, `getPlaceSide` and `place`.
use crate::{interact, inv, utils};
use mod_api::{ClientHost, HostBlockStates};

const SIDES: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

/// `canPlace`: replaceable, and no entity that blocks building inside the block.
pub fn can_place(host: &dyn ClientHost, pos: [i32; 3], check_entities: bool) -> bool {
    can_place_shape(host, pos, check_entities, &[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]])
}

/// `canPlaceBlock` for a block with these collision boxes (min, max).
fn can_place_shape(host: &dyn ClientHost, pos: [i32; 3], check_entities: bool, shape: &[[f64; 6]]) -> bool {
    let Some(level) = host.client_session().client_level() else { return false };
    let replaceable = level.block_state(host, pos).and_then(|s| host.block_states().replaceable(s)).unwrap_or(false);
    if !replaceable {
        return false;
    }
    if !check_entities {
        return true;
    }
    let low = pos.map(f64::from);
    let near = utils::entities_in(host, low.map(|c| c - 4.0), low.map(|c| c + 5.0));
    !near.into_iter().any(|e| {
        let kind = utils::kind(host, e);
        let blocks = crate::mobs::is_living(host, e)
            || kind.ends_with("boat")
            || kind.ends_with("raft")
            || kind.ends_with("minecart")
            || matches!(kind.as_str(), "minecraft:end_crystal" | "minecraft:tnt" | "minecraft:falling_block");
        blocks
            && e.bounding_box(host).is_some_and(|[min, max]| {
                shape.iter().any(|b| (0..3).all(|i| min[i] < low[i] + b[i + 3] && max[i] > low[i] + b[i]))
            })
    })
}

/// `isClickable`: a use on it does something other than placing.
pub fn clickable(host: &dyn ClientHost, state: mod_api::BlockState) -> bool {
    let id = state.block().id(host).to_string();
    let id = id.strip_prefix("minecraft:").unwrap_or(&id);
    host.block_states().has_block_entity(state).unwrap_or(false)
        || matches!(id, "crafting_table" | "loom" | "cartography_table" | "grindstone" | "stonecutter" | "note_block")
        || id.ends_with("anvil")
        || id.ends_with("_button")
        || id.ends_with("_pressure_plate")
        || id.ends_with("_bed")
        || id.ends_with("_fence_gate")
        || id.ends_with("_door")
        || id.ends_with("_trapdoor")
}

/// The neighbour to click against, as the unit step to it.
pub fn place_side(host: &dyn ClientHost, pos: [i32; 3]) -> Option<[i32; 3]> {
    let level = host.client_session().client_level()?;
    let me = utils::player_entity(host)?;
    let p = me.position(host)?;
    let eye = [p[0], p[1] + f64::from(me.eye_height(host)?), p[2]];
    let look: [f64; 3] = std::array::from_fn(|i| f64::from(pos[i]) + 0.5 - eye[i]);
    let mut best = None;
    let mut relevancy = f64::MIN;
    for side in SIDES {
        let next = std::array::from_fn(|i| pos[i] + side[i]);
        let Some(state) = level.block_state(host, next) else { continue };
        if host.block_states().replaceable(state).unwrap_or(true) || clickable(host, state) {
            continue;
        }
        if host.state_fluid_state(state).is_some_and(|f| f.amount > 0) {
            continue;
        }
        let value: f64 = (0..3).map(|i| look[i] * f64::from(side[i])).sum();
        if value > relevancy {
            relevancy = value;
            best = Some(side);
        }
    }
    best
}

/// `place(pos, item, rotate, priority, swingHand, checkEntities, swapBack)`.
pub fn place(host: &mut dyn ClientHost, pos: [i32; 3], item: inv::Found, rotate: bool, swing: bool, check_entities: bool) -> bool {
    let (offhand, slot) = if item.is_offhand() {
        (true, inv::selected(host))
    } else if item.is_hotbar() {
        (false, item.slot)
    } else {
        return false;
    };
    // The check uses the shape of the block in the hand: an ender chest is smaller than a cube.
    let stack = inv::stack(host, if offhand { inv::OFFHAND } else { slot });
    let shape = stack
        .and_then(|s| block_of(host, &s))
        .and_then(|b| host.block_state_id(&b))
        .map(|s| interact::collision_boxes(host, s));
    let cube = vec![[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]];
    if !can_place_shape(host, pos, check_entities, &shape.unwrap_or(cube)) {
        return false;
    }
    let mut point: [f64; 3] = std::array::from_fn(|i| f64::from(pos[i]) + 0.5);
    let (side, neighbour) = match place_side(host, pos) {
        Some(side) => {
            for i in 0..3 {
                point[i] += f64::from(side[i]) * 0.5;
            }
            (side, std::array::from_fn(|i| pos[i] + side[i]))
        }
        None => ([0, 1, 0], pos),
    };
    if rotate {
        if let Some((yaw, pitch)) = interact::angles_to_point(host, point) {
            interact::rotate(host, yaw, pitch);
        }
    }
    inv::swap(host, slot, true);
    if interact::use_item_on(neighbour, side.map(|c| -c), point, offhand) {
        interact::attack_swing(swing);
    }
    inv::swap_back(host);
    true
}

/// The block an item places (`Block.byItem`).
pub fn block_of(host: &dyn ClientHost, stack: &mod_api::ItemStack) -> Option<String> {
    host.item_block(stack.item()).map(|k| k.id(host).to_string())
}

/// `canPlaceBlock(pos, checkEntities, block)`; `block` None is obsidian (`canPlace`).
pub fn can_place_block(host: &dyn ClientHost, pos: [i32; 3], check_entities: bool, block: Option<mod_api::BlockKey>) -> bool {
    let Some(level) = host.client_session().client_level() else { return false };
    let replaceable = level.block_state(host, pos).and_then(|s| host.block_states().replaceable(s)).unwrap_or(false);
    if !replaceable {
        return false;
    }
    if !check_entities {
        return true;
    }
    let block = block.or_else(|| host.block_key("minecraft:obsidian"));
    let state = block.and_then(|b| host.block_state_default(b));
    state.is_none_or(|s| level.is_unobstructed(host, pos, s).unwrap_or(true))
}

/// `BlockUtils.place(pos, item, rotate, priority, swingHand, checkEntities, swapBack)`, with
/// `rotate` as the priority to turn with. The turn and the click then wait for the movement packets.
#[allow(clippy::too_many_arguments)]
pub fn place_at(
    host: &mut dyn ClientHost,
    pos: [i32; 3],
    item: inv::Found,
    rotate: Option<i32>,
    swing: bool,
    check_entities: bool,
    swap_back: bool,
) -> bool {
    let (offhand, slot) = if item.is_offhand() {
        (true, inv::selected(host))
    } else if item.is_hotbar() {
        (false, item.slot)
    } else {
        return false;
    };
    let stack = if offhand { inv::off_hand(host) } else { inv::stack(host, slot) };
    let block = stack.and_then(|s| host.item_block(s.item()));
    if !can_place_block(host, pos, check_entities, block) {
        return false;
    }
    let mut point: [f64; 3] = std::array::from_fn(|i| f64::from(pos[i]) + 0.5);
    let (side, neighbour) = match place_side(host, pos) {
        Some(side) => {
            for i in 0..3 {
                point[i] += f64::from(side[i]) * 0.5;
            }
            (side, std::array::from_fn(|i| pos[i] + side[i]))
        }
        None => ([0, 1, 0], pos),
    };
    let click = move |host: &mut dyn ClientHost| {
        inv::swap(host, slot, swap_back);
        interact(neighbour, side.map(|c| -c), point, offhand, swing);
        if swap_back {
            inv::swap_back(host);
        }
    };
    match rotate {
        Some(priority) => {
            let (yaw, pitch) = interact::angles_to_point(host, point).unwrap_or_default();
            crate::rotations::rotate_then(yaw, pitch, priority, click);
        }
        None => click(host),
    }
    true
}

/// `BlockUtils.interact(hit, hand, swing)`: whether the use succeeded.
pub fn interact(pos: [i32; 3], face: [i32; 3], point: [f64; 3], offhand: bool, swing: bool) -> bool {
    let used = interact::use_item_on(pos, face, point, offhand);
    if used {
        crate::game::interact_swing(offhand, crate::game::SwingMode::of(swing));
    }
    used
}

/// [`interact`] with a hit inside the block.
pub fn interact_inside(pos: [i32; 3], face: [i32; 3], point: [f64; 3], offhand: bool, swing: bool) -> bool {
    let used = interact::use_item_on_inside(pos, face, point, offhand);
    if used {
        crate::game::interact_swing(offhand, crate::game::SwingMode::of(swing));
    }
    used
}
