//! `utils.player.PlayerUtils`, and the parts of `EntityUtils` and `TargetUtils` that modules share.
use crate::utils::{self, SortPriority};
use crate::{damage, game, interact, inv, mobs};
use mod_api::{ClientHost, ClipBlock, ClipFluid, EntityRef, GameMode, HostBlockStates};

type P = [f64; 3];
pub const DIRECTIONS: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
/// `DirectionAccessor.meteor$getHorizontal()`, by 2D index: south, west, north, east.
pub const HORIZONTAL: [[i32; 3]; 4] = [[0, 0, 1], [-1, 0, 0], [0, 0, -1], [1, 0, 0]];

pub fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn center(p: [i32; 3]) -> P {
    p.map(|c| f64::from(c) + 0.5)
}

pub fn on_ground(host: &dyn ClientHost) -> bool {
    // the entity's own flag is a server's: it is false for a client's player
    host.local_is_on_ground()
}

pub fn position(host: &dyn ClientHost) -> P {
    utils::me(host).and_then(|e| e.position(host)).unwrap_or_default()
}

pub fn eye(host: &dyn ClientHost) -> P {
    utils::me(host).and_then(|e| e.eye_position(host)).unwrap_or_default()
}

pub fn block_position(host: &dyn ClientHost) -> [i32; 3] {
    position(host).map(|c| c.floor() as i32)
}

pub fn blast_resistant(host: &dyn ClientHost, pos: [i32; 3]) -> bool {
    let level = host.client_session().client_level();
    level.and_then(|l| l.block_state(host, pos)).and_then(|s| host.block_states().explosion_resistance(s)).unwrap_or(0.0) >= 600.0
}

/// The block's id at a position.
pub fn block_id(host: &dyn ClientHost, pos: [i32; 3]) -> String {
    let block = host.client_session().client_level().and_then(|l| l.block(host, pos));
    block.map(|b| b.id(host).to_string()).unwrap_or_default()
}

/// `centerPlayer()`.
pub fn center_player(host: &mut dyn ClientHost) {
    let [x, y, z] = position(host);
    let at = [x.floor() + 0.5, y, z.floor() + 0.5];
    game::set_position(at);
    game::send_move(host, Some(at), None, None);
}

fn sees(host: &dyn ClientHost, from: P, to: P) -> bool {
    let hit = host.client_session().client_level().and_then(|l| l.clip(host, from, to, ClipBlock::Collider, ClipFluid::None));
    hit.is_none_or(|h| h.miss)
}

/// `canSeeEntity`: its feet or its eyes.
pub fn can_see(host: &dyn ClientHost, e: EntityRef) -> bool {
    let (eye, Some(feet)) = (eye(host), e.position(host)) else { return false };
    sees(host, eye, feet) || e.eye_position(host).is_some_and(|at| sees(host, eye, at))
}

/// `shouldPause(ifBreaking, ifEating, ifDrinking)`.
pub fn should_pause(host: &dyn ClientHost, breaking: bool, eating: bool, drinking: bool) -> bool {
    if breaking && game::is_destroying() {
        return true;
    }
    if !(eating || drinking) || !is_using_item(host) {
        return false;
    }
    let held = [inv::main_hand(host), inv::off_hand(host)];
    let any = |f: &dyn Fn(&mod_api::ItemStack) -> bool| held.iter().flatten().any(f);
    (eating && any(&|s| host.item_default_component(s.item(), "minecraft:food").is_some())) || (drinking && any(&|s| is_potion(host, s)))
}

/// `item instanceof PotionItem`.
pub fn is_potion(host: &dyn ClientHost, s: &mod_api::ItemStack) -> bool {
    ["minecraft:potion", "minecraft:splash_potion", "minecraft:lingering_potion"].iter().any(|i| inv::is(host, Some(s), i))
}

pub fn is_using_item(host: &dyn ClientHost) -> bool {
    host.local_item_use().is_some()
}

/// `isInHole(doubles)`.
pub fn is_in_hole(host: &dyn ClientHost, doubles: bool) -> bool {
    let at = block_position(host);
    let up = [0, 1, 0];
    let mut air = 0;
    for d in DIRECTIONS.into_iter().filter(|d| *d != up) {
        if blast_resistant(host, add(at, d)) {
            continue;
        }
        if !doubles || d == [0, -1, 0] {
            return false;
        }
        air += 1;
        for dir in DIRECTIONS {
            if dir != d.map(|c| -c) && dir != up && !blast_resistant(host, add(add(at, d), dir)) {
                return false;
            }
        }
    }
    air < 2
}

/// `possibleHealthReductions(entities, fall)`.
pub fn possible_health_reductions(host: &dyn ClientHost, entities: bool, fall: bool) -> f32 {
    let Some(me) = utils::me(host) else { return 0.0 };
    let mut taken: f32 = 0.0;
    if entities {
        for e in utils::entities(host) {
            match utils::kind(host, e).as_str() {
                "minecraft:end_crystal" => {
                    if let Some(at) = e.position(host) {
                        taken = taken.max(damage::crystal(host, me, at));
                    }
                }
                // Java's test includes the player itself
                "minecraft:player" if !utils::is_friend(host, e) && within(host, e, 5.0) => {
                    taken = taken.max(damage::attack(host, e, me));
                }
                _ => {}
            }
        }
        if game::beds_explode() {
            let at = block_position(host);
            let level = host.client_session().client_level();
            for x in -6..=6 {
                for y in -6..=6 {
                    for z in -6..=6 {
                        let p = add(at, [x, y, z]);
                        let bed = level.and_then(|l| l.block(host, p)).is_some_and(|b| host.block_in_tag(b, "minecraft:beds") == Some(true));
                        if bed {
                            taken = taken.max(damage::bed(host, me, p.map(f64::from)));
                        }
                    }
                }
            }
        }
    }
    if fall && !crate::modules::is_active("no-fall") && game::fall_distance() > 3.0 {
        let damage = damage::fall(host, me);
        if damage > taken && !is_above_water(host, me) {
            taken = damage;
        }
    }
    taken
}

/// `EntityUtils.isAboveWater`.
pub fn is_above_water(host: &dyn ClientHost, e: EntityRef) -> bool {
    let (Some(level), Some(p)) = (host.client_session().client_level(), e.position(host)) else { return false };
    let [x, top, z] = p.map(|c| c.floor() as i32);
    let bottom = level.height(host).map_or(-64, |h| h.0);
    for y in (bottom + 1..=top).rev() {
        let Some(state) = level.block_state(host, [x, y, z]) else { continue };
        if damage::blocks_motion(host, state, [x, y, z]) {
            return false;
        }
        if level.fluid_state(host, [x, y, z]).is_some_and(|f| f.amount > 0 && f.fluid.id(host).to_string().contains("water")) {
            return true;
        }
    }
    false
}

/// The blocks a box touches (`getBlockStatesIfLoaded(box)`).
pub fn blocks_in(host: &dyn ClientHost, [min, max]: [P; 2]) -> Vec<([i32; 3], mod_api::BlockState)> {
    let Some(level) = host.client_session().client_level() else { return Vec::new() };
    let (a, b) = (min.map(|c| c.floor() as i32), max.map(|c| c.floor() as i32));
    let mut out = Vec::new();
    for x in a[0]..=b[0] {
        for y in a[1]..=b[1] {
            for z in a[2]..=b[2] {
                if let Some(s) = level.block_state(host, [x, y, z]) {
                    out.push(([x, y, z], s));
                }
            }
        }
    }
    out
}

/// `EntityUtils.isInCobweb`.
pub fn is_in_cobweb(host: &dyn ClientHost, e: EntityRef) -> bool {
    e.bounding_box(host).is_some_and(|b| blocks_in(host, b).iter().any(|(_, s)| s.block().id(host) == "minecraft:cobweb"))
}

/// `EntityUtils.getCityBlock`: the closest blast proof block beside the player.
pub fn city_block(host: &dyn ClientHost, target: EntityRef) -> Option<[i32; 3]> {
    let at = target.position(host)?.map(|c| c.floor() as i32);
    let me = position(host);
    let mut best = 36.0;
    let mut found = None;
    for d in HORIZONTAL {
        let p = add(at, d);
        if !matches!(
            block_id(host, p).as_str(),
            "minecraft:obsidian" | "minecraft:netherite_block" | "minecraft:crying_obsidian" | "minecraft:respawn_anchor" | "minecraft:ancient_debris"
        ) {
            continue;
        }
        let distance = utils::squared_distance(me, p.map(f64::from));
        if distance < best {
            best = distance;
            found = Some(p);
        }
    }
    found
}

/// `isWithin(entity, range)`.
pub fn within(host: &dyn ClientHost, e: EntityRef, range: f64) -> bool {
    e.position(host).is_some_and(|p| within_point(host, p, range))
}

pub fn within_point(host: &dyn ClientHost, at: P, range: f64) -> bool {
    utils::squared_distance(position(host), at) <= range * range
}

/// `getTotalHealth()`.
pub fn total_health(host: &dyn ClientHost) -> f32 {
    let me = utils::me(host).and_then(|e| host.living(e));
    me.map_or(0.0, |l| l.health(host).unwrap_or(0.0) + l.absorption(host).unwrap_or(0.0))
}

/// `LivingEntity.isDeadOrDying() || !isAlive()`.
pub fn is_dead(host: &dyn ClientHost, e: EntityRef) -> bool {
    e.position(host).is_none() || mobs::health(host, e).is_some_and(|h| h <= 0.0)
}

/// `TargetUtils.getList`: the good entities by `priority`, at most `max`. The manager's fake players
/// are in the level too, and Java adds them a second time.
pub fn targets(host: &dyn ClientHost, good: &dyn Fn(EntityRef) -> bool, priority: SortPriority, max: usize) -> Vec<EntityRef> {
    let mut list: Vec<EntityRef> = utils::entities(host).into_iter().filter(|e| good(*e)).collect();
    let fakes: Vec<EntityRef> = list.iter().copied().filter(|e| crate::fakeplayer::all().iter().any(|f| f.0 == e.id())).collect();
    list.extend(fakes);
    utils::sort_by_priority(host, &mut list, priority);
    list.truncate(max);
    list
}

/// `TargetUtils.getPlayerTarget`.
pub fn player_target(host: &dyn ClientHost, range: f64, priority: SortPriority) -> Option<EntityRef> {
    let me = utils::me(host)?;
    let good = |e: EntityRef| {
        utils::is_player(host, e)
            && e != me
            && !is_dead(host, e)
            && within(host, e, range)
            && !utils::is_friend(host, e)
            && match crate::fakes::get(e.id()) {
                Some(fake) => !fake.no_hit,
                None => utils::game_mode(host, e) == Some(GameMode::Survival),
            }
    };
    targets(host, &good, priority, 1).first().copied()
}

/// `TargetUtils.isBadTarget`.
pub fn is_bad_target(host: &dyn ClientHost, target: Option<EntityRef>, range: f64) -> bool {
    target.is_none_or(|t| !within(host, t, range) || is_dead(host, t))
}

/// `Rotations.getYaw(target)`, `getPitch(target)` of a point.
pub fn angles(host: &dyn ClientHost, at: P) -> (f64, f64) {
    interact::angles_to_point(host, at).unwrap_or_default()
}
