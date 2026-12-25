//! `utils.entity.DamageUtils`: what an explosion, a hit or a fall would do.
use crate::{game, interact, inv, mobs, utils};
use mod_api::{AttributeOperation, BlockState, ClientHost, EntityRef, EquipmentSlot, HostBlockStates, ItemStack, LevelRef, LivingRef, Tag};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

type P = [f64; 3];
type Boxes = Rc<Vec<[f64; 6]>>;

/// `HIT_FACTORY`, or `getOverridingHitFactory` with a block as if it were at a position. It remembers
/// the blocks it has read: make one for each round of calculations, not one to keep.
#[derive(Default)]
pub struct Raycast {
    /// The block, and the collision boxes it is taken to have (none for air).
    over: Option<([i32; 3], Boxes)>,
    seen: RefCell<HashMap<[i32; 3], Option<Boxes>>>,
}

impl Raycast {
    /// `getOverridingHitFactory(pos, Blocks.OBSIDIAN)`; the blocks already read are kept.
    pub fn obsidian_at(&mut self, pos: [i32; 3]) {
        self.over = Some((pos, Rc::new(vec![[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]])));
    }
    /// `getOverridingHitFactory(pos, Blocks.AIR)`.
    pub fn air_at(&mut self, pos: [i32; 3]) {
        self.over = Some((pos, Rc::default()));
    }
    pub fn no_override(&mut self) {
        self.over = None;
    }

    /// Whether the block at `pos` stops the ray.
    fn hits(&self, host: &dyn ClientHost, level: LevelRef, start: P, end: P, pos: [i32; 3]) -> bool {
        if let Some((at, boxes)) = &self.over {
            if *at == pos {
                return clip(boxes, start, end, pos);
            }
        }
        let boxes = self.seen.borrow_mut().entry(pos).or_insert_with(|| {
            let state = level.block_state(host, pos)?;
            let resistant = host.block_states().explosion_resistance(state).is_some_and(|r| r >= 600.0);
            resistant.then(|| Rc::new(interact::collision_boxes(host, state)))
        }).clone();
        boxes.is_some_and(|b| clip(&b, start, end, pos))
    }

    /// `BlockGetter.traverseBlocks`: anything between the two points.
    fn blocked(&self, host: &dyn ClientHost, level: LevelRef, from: P, to: P) -> bool {
        traverse(from, to, |at| self.hits(host, level, from, to, at))
    }
}

/// `BlockGetter.traverseBlocks`: whether `hits` says yes to a block on the way.
pub fn traverse(from: P, to: P, mut hits: impl FnMut([i32; 3]) -> bool) -> bool {
    if from == to {
        return false;
    }
    let lerp = |a: f64, b: f64| a + -1.0e-7 * (b - a);
    let end: P = std::array::from_fn(|i| lerp(to[i], from[i]));
    let start: P = std::array::from_fn(|i| lerp(from[i], to[i]));
    let mut at = start.map(|c| c.floor() as i32);
    if hits(at) {
        return true;
    }
    let d: P = std::array::from_fn(|i| end[i] - start[i]);
    let sign = d.map(|c| if c == 0.0 { 0 } else if c > 0.0 { 1 } else { -1 });
    let step: P = std::array::from_fn(|i| if sign[i] == 0 { f64::MAX } else { f64::from(sign[i]) / d[i] });
    let frac = start.map(|c| c - c.floor());
    let mut t: P = std::array::from_fn(|i| step[i] * if sign[i] > 0 { 1.0 - frac[i] } else { frac[i] });
    while t[0] <= 1.0 || t[1] <= 1.0 || t[2] <= 1.0 {
        let axis = if t[0] < t[1] {
            if t[0] < t[2] { 0 } else { 2 }
        } else if t[1] < t[2] {
            1
        } else {
            2
        };
        at[axis] += sign[axis];
        t[axis] += step[axis];
        if hits(at) {
            return true;
        }
    }
    false
}

/// `VoxelShape.clip(start, end, pos) != null`.
pub fn clip(boxes: &[[f64; 6]], start: P, end: P, pos: [i32; 3]) -> bool {
    let d: P = std::array::from_fn(|i| end[i] - start[i]);
    if boxes.is_empty() || d.iter().map(|c| c * c).sum::<f64>() < 1.0e-7 {
        return false;
    }
    let at: P = std::array::from_fn(|i| start[i] + d[i] * 0.001 - f64::from(pos[i]));
    boxes.iter().any(|b| (0..3).all(|i| at[i] >= b[i] && at[i] < b[i + 3]) || clip_box(b, start, d, pos))
}

/// `AABB.clip`: the box's near face on some axis, crossed within the ray.
fn clip_box(b: &[f64; 6], start: P, d: P, pos: [i32; 3]) -> bool {
    let min: P = std::array::from_fn(|i| b[i] + f64::from(pos[i]));
    let max: P = std::array::from_fn(|i| b[i + 3] + f64::from(pos[i]));
    (0..3).any(|a| {
        let face = if d[a] > 1.0e-7 {
            min[a]
        } else if d[a] < -1.0e-7 {
            max[a]
        } else {
            return false;
        };
        let t = (face - start[a]) / d[a];
        0.0 < t && t < 1.0 && (0..3).filter(|i| *i != a).all(|i| {
            let c = start[i] + t * d[i];
            min[i] - 1.0e-7 < c && c < max[i] + 1.0e-7
        })
    })
}

/// `AABB.clip(from, to)`: where the ray enters the box.
pub fn clip_point(lo: P, hi: P, from: P, to: P) -> Option<P> {
    let d: P = std::array::from_fn(|i| to[i] - from[i]);
    (0..3)
        .filter_map(|a| {
            let face = if d[a] > 1.0e-7 { lo[a] } else if d[a] < -1.0e-7 { hi[a] } else { return None };
            let t = (face - from[a]) / d[a];
            let at: P = std::array::from_fn(|i| from[i] + t * d[i]);
            (0.0 < t && t < 1.0 && (0..3).all(|i| i == a || (lo[i] - 1.0e-7 < at[i] && at[i] < hi[i] + 1.0e-7))).then_some((t, at))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, at)| at)
}

/// `getExposure`.
fn exposure(host: &dyn ClientHost, level: LevelRef, source: P, [min, max]: [P; 2], ray: &Raycast) -> f32 {
    let diff: P = std::array::from_fn(|i| max[i] - min[i]);
    let step = diff.map(|d| 1.0 / (d * 2.0 + 1.0));
    if !step.iter().all(|s| *s > 0.0) {
        return 0.0;
    }
    let off = |s: f64| (1.0 - (1.0 / s).floor() * s) * 0.5;
    let (xo, zo) = (off(step[0]), off(step[2]));
    let step: P = std::array::from_fn(|i| step[i] * diff[i]);
    let (mut misses, mut hits) = (0, 0);
    let mut x = min[0] + xo;
    while x <= max[0] + xo {
        let mut y = min[1];
        while y <= max[1] {
            let mut z = min[2] + zo;
            while z <= max[2] + zo {
                if !ray.blocked(host, level, [x, y, z], source) {
                    misses += 1;
                }
                hits += 1;
                z += step[2];
            }
            y += step[1];
        }
        x += step[0];
    }
    misses as f32 / hits as f32
}

/// The kinds of `DamageSource` Meteor asks about.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Explosion,
    PlayerAttack,
    MobAttack,
    Fall,
}

pub const CRYSTAL: f32 = 12.0;
pub const BED: f32 = 10.0;
pub const ANCHOR: f32 = 10.0;

/// `explosionDamage(target, targetPos, targetBox, explosionPos, power, raycastFactory)`.
pub fn explosion_at(host: &dyn ClientHost, target: EntityRef, pos: P, target_box: [P; 2], at: P, power: f32, ray: &Raycast) -> f32 {
    let Some(level) = host.client_session().client_level() else { return 0.0 };
    let distance = utils::squared_distance(pos, at).sqrt();
    if distance > f64::from(power) {
        return 0.0;
    }
    let exposure = f64::from(exposure(host, level, at, target_box, ray));
    let impact = (1.0 - distance / f64::from(power)) * exposure;
    let damage = ((impact * impact + impact) / 2.0 * 7.0 * 12.0 + 1.0) as i32 as f32;
    reductions(host, damage, target, Source::Explosion)
}

/// `explosionDamage(target, explosionPos, power, predictMovement, raycastFactory)`: nothing for a
/// player in creative.
pub fn explosion(host: &dyn ClientHost, target: EntityRef, at: P, power: f32, predict: bool, ray: &Raycast) -> f32 {
    if utils::is_player(host, target) && utils::game_mode(host, target) == Some(mod_api::GameMode::Creative) {
        return 0.0;
    }
    let (Some(mut pos), Some(mut b)) = (target.position(host), target.bounding_box(host)) else { return 0.0 };
    if predict {
        let v = target.velocity(host).unwrap_or_default();
        for i in 0..3 {
            pos[i] += v[i];
            b[0][i] += v[i];
            b[1][i] += v[i];
        }
    }
    explosion_at(host, target, pos, b, at, power, ray)
}

/// `crystalDamage(target, crystal)`.
pub fn crystal(host: &dyn ClientHost, target: EntityRef, at: P) -> f32 {
    explosion(host, target, at, CRYSTAL, false, &Raycast::default())
}

/// `bedDamage(target, bed)`.
pub fn bed(host: &dyn ClientHost, target: EntityRef, at: P) -> f32 {
    explosion(host, target, at, BED, false, &Raycast::default())
}

/// `anchorDamage(target, anchor)`: the anchor's own block is gone.
pub fn anchor(host: &dyn ClientHost, target: EntityRef, at: P) -> f32 {
    let mut ray = Raycast::default();
    ray.air_at(at.map(|c| c.floor() as i32));
    explosion(host, target, at, ANCHOR, false, &ray)
}

fn is_me(host: &dyn ClientHost, e: EntityRef) -> bool {
    host.local_player().is_some_and(|p| p.entity() == e)
}

fn me_living(host: &dyn ClientHost, e: EntityRef) -> Option<LivingRef> {
    if is_me(host, e) { host.living(e) } else { None }
}

/// `getAttributeValue`: this client's own, the value the server synced, or the type's default.
pub fn attribute(host: &dyn ClientHost, e: EntityRef, id: &str) -> f64 {
    if let Some(v) = me_living(host, e).and_then(|l| l.attribute_value(host, id)) {
        return v;
    }
    game::attribute_index(id)
        .and_then(|i| mobs::attribute(e.id(), i))
        .or_else(|| host.entity_type_default_attribute(&utils::kind(host, e), id))
        .unwrap_or(0.0)
}

/// `getAttackDamage(attacker, target)`: with what it holds.
pub fn attack(host: &dyn ClientHost, attacker: EntityRef, target: EntityRef) -> f32 {
    let item = attribute(host, attacker, "minecraft:attack_damage") as f32;
    let weapon = mobs::equipment(host, attacker, EquipmentSlot::MainHand);
    let source = attack_source(host, attacker);
    let damage = modify(host, attacker, target, weapon.as_ref(), item);
    reductions(host, damage, target, source)
}

fn attack_source(host: &dyn ClientHost, attacker: EntityRef) -> Source {
    if utils::is_player(host, attacker) { Source::PlayerAttack } else { Source::MobAttack }
}

/// `getAttackDamage(mc.player, target, weapon)`: as if the player held that stack.
pub fn attack_with(host: &dyn ClientHost, target: EntityRef, weapon: Option<&ItemStack>) -> f32 {
    const ID: &str = "minecraft:attack_damage";
    let Some(me) = utils::player_entity(host) else { return 0.0 };
    let living = host.living(me);
    let base = living.and_then(|l| l.attribute_base(host, ID)).unwrap_or(1.0);
    let mut mods: Vec<(String, f64, AttributeOperation)> = living
        .and_then(|l| l.attribute_modifiers(host, ID))
        .unwrap_or_default()
        .into_iter()
        .map(|m| (m.id.to_string(), m.amount, m.operation))
        .filter(|m| m.0 != "minecraft:base_attack_damage")
        .collect();
    for m in weapon.map(|w| attribute_modifiers(host, w)).unwrap_or_default() {
        if m.attribute == ID && matches!(m.slot.as_str(), "mainhand" | "hand" | "any") {
            mods.retain(|o| o.0 != m.id);
            mods.push((m.id, m.amount, m.operation));
        }
    }
    let sum = |op: AttributeOperation| mods.iter().filter(move |m| m.2 == op).map(|m| m.1);
    let added = base + sum(AttributeOperation::AddValue).sum::<f64>();
    let mut value = added + sum(AttributeOperation::AddMultipliedBase).map(|a| added * a).sum::<f64>();
    for a in sum(AttributeOperation::AddMultipliedTotal) {
        value *= 1.0 + a;
    }
    let damage = modify(host, me, target, weapon, value.clamp(0.0, 2048.0) as f32);
    reductions(host, damage, target, Source::PlayerAttack)
}

/// One line of an item's `ATTRIBUTE_MODIFIERS`.
pub struct ItemModifier {
    pub attribute: String,
    pub id: String,
    pub amount: f64,
    pub operation: AttributeOperation,
    pub slot: String,
}

fn text(t: &Tag) -> Option<String> {
    match t {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

fn number(t: &Tag) -> Option<f64> {
    Some(match t {
        Tag::Double(v) => f64::from_bits(*v),
        Tag::Float(v) => f64::from(f32::from_bits(*v)),
        Tag::Int(v) => f64::from(*v),
        Tag::Long(v) => *v as f64,
        Tag::Short(v) => f64::from(*v),
        Tag::Byte(v) => f64::from(*v),
        _ => return None,
    })
}

/// `stack.get(DataComponents.ATTRIBUTE_MODIFIERS)`; empty when it has none.
pub fn attribute_modifiers(host: &dyn ClientHost, stack: &ItemStack) -> Vec<ItemModifier> {
    let Some(tag) = inv::component(host, stack, "minecraft:attribute_modifiers") else { return Vec::new() };
    let list = match &tag {
        Tag::Compound(c) => c.iter().find(|(k, _)| k.to_string_lossy() == "modifiers").map(|(_, v)| v.clone()),
        _ => Some(tag),
    };
    let Some(Tag::List(list)) = list else { return Vec::new() };
    let full = |s: String| if s.contains(':') { s } else { format!("minecraft:{s}") };
    let one = |t: &Tag| {
        let Tag::Compound(c) = t else { return None };
        let get = |key: &str| c.iter().find(|(k, _)| k.to_string_lossy() == key).map(|(_, v)| v);
        Some(ItemModifier {
            attribute: full(text(get("type")?)?),
            id: full(text(get("id")?)?),
            amount: number(get("amount")?)?,
            operation: match text(get("operation")?)?.as_str() {
                "add_multiplied_base" => AttributeOperation::AddMultipliedBase,
                "add_multiplied_total" => AttributeOperation::AddMultipliedTotal,
                _ => AttributeOperation::AddValue,
            },
            slot: get("slot").and_then(text).unwrap_or_else(|| "any".to_owned()),
        })
    };
    list.iter().filter_map(one).collect()
}

fn level_of(enchantments: &[(String, u32)], id: &str) -> f32 {
    enchantments.iter().find(|e| e.0 == id).map_or(0.0, |e| e.1 as f32)
}

/// `modifyAttackDamage`.
fn modify(host: &dyn ClientHost, attacker: EntityRef, target: EntityRef, weapon: Option<&ItemStack>, mut damage: f32) -> f32 {
    let enchantments = weapon.map(inv::enchantments).unwrap_or_default();
    let kind = utils::kind(host, target);
    let mut extra = 0.0;
    let sharpness = level_of(&enchantments, "minecraft:sharpness");
    if sharpness > 0.0 {
        extra += 1.0 + 0.5 * (sharpness - 1.0);
    }
    for (id, tag) in [
        ("minecraft:bane_of_arthropods", "minecraft:sensitive_to_bane_of_arthropods"),
        ("minecraft:impaling", "minecraft:sensitive_to_impaling"),
        ("minecraft:smite", "minecraft:sensitive_to_smite"),
    ] {
        let level = level_of(&enchantments, id);
        if level > 0.0 && host.entity_type_in_tag(&kind, tag) {
            extra += 2.5 * level;
        }
    }
    if utils::is_player(host, attacker) {
        // only this client's own charge and movement are known: another player's counter is never
        // reset on a client, and it never falls there
        let me = is_me(host, attacker);
        let charge = if me { host.local_attack_strength_scale(0.5).unwrap_or(1.0) } else { 1.0 };
        damage *= 0.2 + charge * charge * 0.8;
        extra *= charge;
        let fall = if me { crate::game::fall_distance() } else { 0.0 };
        if inv::is(host, weapon, "minecraft:mace") {
            let mut bonus = mace_bonus(host, attacker, fall);
            if bonus > 0.0 {
                if level_of(&enchantments, "minecraft:density") > 0.0 {
                    bonus += (0.5 * fall) as f32;
                }
                damage += bonus;
            }
        }
        if charge > 0.9 && fall > 0.0 && me && can_crit(host, attacker) {
            damage *= 1.5;
        }
    }
    damage + extra
}

/// `MaceItem.getAttackDamageBonus` on a client.
fn mace_bonus(host: &dyn ClientHost, attacker: EntityRef, fall: f64) -> f32 {
    if fall <= 1.5 || (is_me(host, attacker) && host.local_is_fall_flying()) {
        return 0.0;
    }
    if fall <= 3.0 {
        (4.0 * fall) as f32
    } else if fall <= 8.0 {
        (12.0 + 2.0 * (fall - 3.0)) as f32
    } else {
        (22.0 + fall - 8.0) as f32
    }
}

fn can_crit(host: &dyn ClientHost, me: EntityRef) -> bool {
    !host.local_is_on_ground()
        && !host.living(me).and_then(|l| l.is_climbing(host)).unwrap_or(false)
        && !me.is_in_water(host).unwrap_or(false)
        && effect(host, me, "minecraft:blindness").is_none()
        && !me.is_passenger(host).unwrap_or(false)
}

/// The amplifier of an effect. A client is only told of its own player's effects.
pub fn effect(host: &dyn ClientHost, e: EntityRef, id: &str) -> Option<i32> {
    let key = host.effect_key(id)?;
    me_living(host, e)?.effect(host, key).map(|e| e.amplifier)
}

/// `fallDamage(mc.player)`.
pub fn fall(host: &dyn ClientHost, me: EntityRef) -> f32 {
    if host.local_is_flying() || effect(host, me, "minecraft:slow_falling").is_some() || effect(host, me, "minecraft:levitation").is_some() {
        return 0.0;
    }
    let (Some(level), Some(p)) = (host.client_session().client_level(), me.position(host)) else { return 0.0 };
    let block = p.map(|c| c.floor() as i32);
    let (bottom, height) = level.height(host).unwrap_or((-64, 384));
    let top = bottom + height;
    let motion_blocking = |y: i32| {
        let at = [block[0], y, block[2]];
        let state = level.block_state(host, at);
        state.is_some_and(|s| blocks_motion(host, s, at) || host.state_fluid_state(s).is_some_and(|f| f.amount > 0))
    };
    // the MOTION_BLOCKING heightmap, which this client has not got
    let covered = (block[1]..top).rev().any(motion_blocking);
    if !covered {
        let surface = (bottom..block[1]).rev().find(|y| motion_blocking(*y)).map_or(bottom, |y| y + 1);
        return fall_reductions(host, me, p[1], surface);
    }
    let hit = level.clip(host, p, [p[0], f64::from(bottom), p[2]], mod_api::ClipBlock::Collider, mod_api::ClipFluid::Water);
    match hit {
        Some(h) if !h.miss => fall_reductions(host, me, p[1], h.block[1]),
        _ => 0.0,
    }
}

fn fall_reductions(host: &dyn ClientHost, me: EntityRef, y: f64, surface: i32) -> f32 {
    let mut height = (y - f64::from(surface) + crate::game::fall_distance() - 3.0) as i32;
    if let Some(amplifier) = effect(host, me, "minecraft:jump_boost") {
        height -= amplifier + 1;
    }
    reductions(host, height as f32, me, Source::Fall)
}

/// `BlockStateBase.blocksMotion`.
pub fn blocks_motion(host: &dyn ClientHost, state: BlockState, pos: [i32; 3]) -> bool {
    let id = state.block().id(host).to_string();
    id != "minecraft:cobweb" && id != "minecraft:bamboo_sapling" && game::is_solid(pos)
}

/// `calculateReductions`.
pub fn reductions(host: &dyn ClientHost, mut damage: f32, e: EntityRef, source: Source) -> f32 {
    // `scalesWithDifficulty`: an explosion always, an attack when a mob made it
    if matches!(source, Source::Explosion | Source::MobAttack) {
        match crate::client::difficulty() {
            "easy" => damage = (damage / 2.0 + 1.0).min(damage),
            "hard" => damage *= 1.5,
            _ => {}
        }
    }
    if mobs::is_living(host, e) || is_me(host, e) {
        let armor = attribute(host, e, "minecraft:armor").floor() as f32;
        let toughness = attribute(host, e, "minecraft:armor_toughness") as f32;
        // CombatRules.getDamageAfterAbsorb
        let f = 2.0 + toughness / 4.0;
        let g = (armor - damage / f).max(armor * 0.2).min(20.0);
        // Meteor takes armor off every kind, falls too
        damage *= 1.0 - g / 25.0;
        if let Some(amplifier) = effect(host, e, "minecraft:resistance") {
            damage = (damage * (1.0 - (amplifier + 1) as f32 * 0.2)).max(0.0);
        }
        damage = protection(host, e, damage, source);
    }
    damage.max(0.0)
}

/// `protectionReduction`.
fn protection(host: &dyn ClientHost, e: EntityRef, damage: f32, source: Source) -> f32 {
    let mut total = 0.0;
    for slot in [EquipmentSlot::Feet, EquipmentSlot::Legs, EquipmentSlot::Chest, EquipmentSlot::Head, EquipmentSlot::Body] {
        let Some(stack) = mobs::equipment(host, e, slot) else { continue };
        let levels = inv::enchantments(&stack);
        total += level_of(&levels, "minecraft:protection");
        if source == Source::Explosion {
            total += 2.0 * level_of(&levels, "minecraft:blast_protection");
        }
        if source == Source::Fall {
            total += 3.0 * level_of(&levels, "minecraft:feather_falling");
        }
    }
    damage * (1.0 - total.clamp(0.0, 20.0) / 25.0)
}
