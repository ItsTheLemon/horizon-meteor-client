//! `systems.modules.render.Trajectories` and `utils.entity.simulator.ProjectileEntitySimulator`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, ShapeMode, rgba};
use crate::settings::{ListOf, Setting, Settings, boolean, color, double, int, list};
use crate::utils;
use mod_api::{ClientHost, EntityRef, Hand, HostBlockStates, Identifier, ItemStack, Tag};

/// The items `itemFilter` accepts, in registry order: `getDefaultItems`.
/// The items `itemFilter` accepts: `getDefaultItems`.
pub const ITEMS: [&str; 13] = [
    "minecraft:bow",
    "minecraft:snowball",
    "minecraft:fishing_rod",
    "minecraft:egg",
    "minecraft:blue_egg",
    "minecraft:brown_egg",
    "minecraft:ender_pearl",
    "minecraft:experience_bottle",
    "minecraft:wind_charge",
    "minecraft:splash_potion",
    "minecraft:lingering_potion",
    "minecraft:trident",
    "minecraft:crossbow",
];

/// The stack's item, if it is one of [`ITEMS`].
fn item_id(host: &dyn ClientHost, stack: &ItemStack) -> Option<&'static str> {
    ITEMS.iter().copied().find(|id| Identifier::parse(id).ok().and_then(|i| host.item_key(&i)) == Some(stack.item()))
}

fn water(host: &dyn ClientHost, fluid: mod_api::FluidState) -> bool {
    ["minecraft:water", "minecraft:flowing_water"].iter().any(|id| host.fluid_key(id) == Some(fluid.fluid))
}

const MULTISHOT_OFFSET: f64 = 10.0 * std::f64::consts::PI / 180.0;

/// Which of the engine's three motion orders an entity follows.
#[derive(Clone, Copy, PartialEq)]
enum Order {
    /// `ThrowableProjectile`, `AbstractHurtingProjectile`: gravity, drag, position.
    Thrown,
    /// `AbstractArrow`: position, drag, gravity.
    Arrow,
    /// `LlamaSpit`: as an arrow, without its piercing hits.
    Spit,
    /// Fishing bobbers and firework rockets: gravity, position, drag.
    Other,
}

/// `MotionData`, with the entity's order and box.
#[derive(Clone, Copy)]
struct Motion {
    power: f32,
    roll: f64,
    gravity: f64,
    air: f64,
    water: f64,
    order: Order,
    width: f64,
}

impl Motion {
    /// `shouldBounceOnWorldBorder()`: arrows and tridents, and the fishing bobber.
    fn bounces(&self) -> bool {
        self.order == Order::Arrow || self.order == Order::Other && self.gravity > 0.0
    }
}

thread_local! {
    /// The client's world border, [min x, min z, max x, max z] (`native/sync.rs` keeps it).
    static BORDER: std::cell::Cell<[f64; 4]> = const { std::cell::Cell::new([-3.0e7, -3.0e7, 3.0e7, 3.0e7]) };
}

pub fn set_border(bounds: [f64; 4]) {
    BORDER.set(bounds);
}

/// `CollisionGetter.clipIncludingBorder`: where a ray from inside the world border that ends outside stops, and
/// `Direction.getApproximateNearest` of its way.
fn border_stop(from: [f64; 3], end: [f64; 3], [x0, z0, x1, z1]: [f64; 4]) -> Option<([f64; 3], mod_api::BlockFace)> {
    use mod_api::BlockFace::*;
    let within = |p: [f64; 3]| p[0] >= x0 && p[0] < x1 && p[2] >= z0 && p[2] < z1;
    if !within(from) || within(end) {
        return None;
    }
    let inset = f64::from(1.0e-5_f32);
    let clamp = |v: f64, low: f64, high: f64| if v < low { low } else { v.min(high) };
    let at = [clamp(end[0], x0, x1 - inset), end[1], clamp(end[2], z0, z1 - inset)];
    let d = [end[0] - from[0], end[1] - from[1], end[2] - from[2]];
    let mut best = (North, 0.0);
    for (face, along) in [(Down, -d[1]), (Up, d[1]), (North, -d[2]), (South, d[2]), (West, -d[0]), (East, d[0])] {
        if along > best.1 {
            best = (face, along);
        }
    }
    Some((at, best.0))
}

const fn motion(power: f32, roll: f64, gravity: f64, air: f32, water: f32, order: Order, width: f64) -> Motion {
    Motion { power, roll, gravity, air: air as f64, water: water as f64, order, width }
}

const EGG: Motion = motion(1.5, 0.0, 0.03, 0.99, 0.8, Order::Thrown, 0.25);
const EXPERIENCE_BOTTLE: Motion = motion(0.7, -20.0, 0.07, 0.99, 0.8, Order::Thrown, 0.25);
const POTION: Motion = motion(0.5, -20.0, 0.05, 0.99, 0.8, Order::Thrown, 0.25);
const EXPLOSIVE: Motion = motion(0.0, 0.0, 0.0, 1.0, 1.0, Order::Thrown, 0.3125);
const WIND_CHARGE: Motion = motion(1.5, 0.0, 0.0, 1.0, 1.0, Order::Thrown, 0.3125);
const ARROW: Motion = motion(0.0, 0.0, 0.05, 0.99, 0.6, Order::Arrow, 0.5);
const TRIDENT: Motion = motion(2.5, 0.0, 0.05, 0.99, 0.99, Order::Arrow, 0.5);
const FIREWORK_ROCKET: Motion = motion(0.0, 0.0, 0.0, 1.0, 1.0, Order::Other, 0.25);
const FISHING_BOBBER: Motion = motion(0.0, 0.0, 0.03, 0.92, 0.0, Order::Other, 0.25);
const LLAMA_SPIT: Motion = motion(1.5, 0.0, 0.06, 0.99, 0.0, Order::Spit, 0.25);

struct Simulator {
    pos: [f64; 3],
    velocity: [f64; 3],
    data: Motion,
    in_water: bool,
    tick_count: i32,
    pierce: u32,
    wind_charge: bool,
}

/// What a step hit, and whether the path ends here.
struct Step {
    stop: bool,
    block: Option<([f64; 3], mod_api::BlockFace)>,
    entities: Vec<(EntityRef, [f64; 3])>,
}

impl Step {
    fn miss() -> Self {
        Step { stop: true, block: None, entities: Vec::new() }
    }
}

pub fn pickable(host: &dyn ClientHost, e: EntityRef) -> bool {
    // spectators are not among the ray's candidates
    if e.is_alive(host) == Some(false) {
        return false;
    }
    let kind = utils::kind(host, e);
    let kind = kind.strip_prefix("minecraft:").unwrap_or(&kind);
    !(matches!(
        kind,
        "item" | "experience_orb" | "arrow" | "spectral_arrow" | "trident" | "snowball" | "egg" | "ender_pearl"
            | "experience_bottle" | "splash_potion" | "lingering_potion" | "llama_spit" | "fishing_bobber"
            | "firework_rocket" | "area_effect_cloud" | "marker" | "lightning_bolt" | "evoker_fangs" | "eye_of_ender"
            | "ominous_item_spawner" | "small_fireball" | "wither_skull" | "dragon_fireball"
    ) || kind.ends_with("_display"))
}

impl Simulator {
    fn start(data: Motion, pos: [f64; 3], velocity: [f64; 3]) -> Self {
        Simulator { pos, velocity, data, in_water: false, tick_count: 0, pierce: 0, wind_charge: false }
    }

    fn tick_touching_water(&mut self, host: &dyn ClientHost) {
        let half = self.data.width / 2.0;
        let min = [self.pos[0] - half + 0.001, self.pos[1] + 0.001, self.pos[2] - half + 0.001];
        let max = [self.pos[0] + half - 0.001, self.pos[1] + self.data.width - 0.001, self.pos[2] + half - 0.001];
        self.in_water = false;
        let Some(level) = host.client_session().client_level() else { return };
        for x in min[0].floor() as i32..max[0].ceil() as i32 {
            for y in min[1].floor() as i32..max[1].ceil() as i32 {
                for z in min[2].floor() as i32..max[2].ceil() as i32 {
                    let Some(fluid) = level.fluid_state(host, [x, y, z]).filter(|f| !f.is_empty()) else { continue };
                    if !water(host, fluid) {
                        continue;
                    }
                    let same_above = level
                        .fluid_state(host, [x, y + 1, z])
                        .is_some_and(|a| !a.is_empty() && water(host, a));
                    let height = if same_above { 1.0 } else { f64::from(fluid.amount) / 9.0 };
                    if f64::from(y) + height >= min[1] {
                        self.in_water = true;
                        return;
                    }
                }
            }
        }
    }

    fn drag(&mut self) {
        let drag = if self.in_water { self.data.water } else { self.data.air };
        self.velocity = self.velocity.map(|v| v * drag);
    }

    fn advance(&mut self) {
        for a in 0..3 {
            self.pos[a] += self.velocity[a];
        }
    }

    fn tick(&mut self, host: &dyn ClientHost, me: Option<EntityRef>) -> Step {
        self.tick_count += 1;
        let prev = self.pos;
        match self.data.order {
            Order::Thrown => {
                self.velocity[1] -= self.data.gravity;
                self.drag();
                self.advance();
                self.tick_touching_water(host);
            }
            Order::Arrow | Order::Spit => {
                self.advance();
                self.drag();
                self.velocity[1] -= self.data.gravity;
                self.tick_touching_water(host);
            }
            Order::Other => {
                self.tick_touching_water(host);
                self.velocity[1] -= self.data.gravity;
                self.advance();
                self.drag();
            }
        }
        let Some(level) = host.client_session().client_level() else { return Step::miss() };
        if level.height(host).is_some_and(|(min, _)| self.pos[1] < f64::from(min)) || self.pos == prev {
            return Step::miss();
        }
        self.collision(host, level, prev, me)
    }

    fn collision(&mut self, host: &dyn ClientHost, level: mod_api::LevelRef, prev: [f64; 3], me: Option<EntityRef>) -> Step {
        let fluids = if self.data.water == 0.0 { mod_api::ClipFluid::Any } else { mod_api::ClipFluid::None };
        // None: the ray entered an unloaded column
        let Some(block) = level.clip(host, prev, self.pos, mod_api::ClipBlock::Collider, fluids) else {
            return Step::miss();
        };
        let mut to = if block.miss { self.pos } else { block.location };
        let mut block = (!block.miss).then_some((block.location, block.face));
        let border = border_stop(prev, to, BORDER.get());
        if let Some((at, face)) = border {
            (to, block) = (at, Some((at, face)));
        }
        let margin = f64::from(((self.tick_count - 2) as f32 / 20.0).clamp(0.0, 0.3));
        let first = self.tick_count <= 1;
        let entities: Vec<(EntityRef, [f64; 3])> = level
            .ray_trace_entities(host, prev, to, margin, None)
            .unwrap_or_default()
            .into_iter()
            .filter(|h| pickable(host, h.entity) && !(first && Some(h.entity) == me))
            .map(|h| (h.entity, h.location))
            .collect();
        if self.data.order == Order::Arrow {
            if entities.is_empty() {
                return self.hit_block(block, border.is_some());
            }
            let mut stop = false;
            let mut hits = Vec::new();
            for (entity, location) in entities {
                if !self.hit_entity(host, entity, location) {
                    break;
                }
                hits.push((entity, location));
                if self.pierce == 0 {
                    stop = true;
                    break;
                }
                self.pierce -= 1;
            }
            Step { stop, block: None, entities: hits }
        } else {
            let Some(&(entity, location)) = entities.first() else { return self.hit_block(block, border.is_some()) };
            if self.hit_entity(host, entity, location) {
                Step { stop: true, block: None, entities: vec![(entity, location)] }
            } else {
                Step { stop: false, block: None, entities: Vec::new() }
            }
        }
    }

    fn hit_block(&mut self, block: Option<([f64; 3], mod_api::BlockFace)>, border: bool) -> Step {
        if let Some((location, _)) = block {
            self.pos = location;
        }
        if border && self.data.bounces() {
            self.velocity = self.velocity.map(|v| v * -0.5 * 0.2);
            return Step { stop: false, block, entities: Vec::new() };
        }
        Step { stop: block.is_some(), block, entities: Vec::new() }
    }

    fn hit_entity(&mut self, host: &dyn ClientHost, entity: EntityRef, location: [f64; 3]) -> bool {
        self.pos = location;
        if !self.wind_charge && utils::kind(host, entity) == "minecraft:breeze" {
            self.velocity = self.velocity.map(|v| v * -0.5);
            return false;
        }
        let blocks = || {
            if utils::me(host) == Some(entity) {
                return host.living(entity).and_then(|l| l.is_blocking(host)) == Some(true);
            }
            crate::mobs::is_blocking(host, entity)
        };
        if self.data.order == Order::Arrow && blocks() {
            self.velocity = self.velocity.map(|v| v * -0.5 * 0.2);
            return self.velocity.iter().map(|v| v * v).sum::<f64>() < 1.0e-7;
        }
        true
    }
}

/// The positions `ProjectileEntitySimulator` puts a fired projectile at, over `steps` (0: no limit).
pub fn fired_points(host: &dyn ClientHost, e: EntityRef, steps: i32) -> Vec<[f64; 3]> {
    let Some(mut sim) = Trajectories::flying(host, e) else { return Vec::new() };
    let me = utils::player_entity(host);
    let mut points = Vec::new();
    // "no limit" still has to end within a tick
    for _ in 0..if steps > 0 { steps } else { 100_000 } {
        points.push(sim.pos);
        if sim.tick(host, me).stop {
            break;
        }
    }
    points
}

fn view_vector(yaw: f64, pitch: f64) -> [f64; 3] {
    let (p, y) = (pitch.to_radians(), -yaw.to_radians());
    [y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

/// The eyes' height; one's own is the crouching one while only the server is told of sneaking.
fn eye_height(host: &dyn ClientHost, user: EntityRef, me: bool) -> Option<f64> {
    if me && (crate::modules::movement::no_slow::air_strict() || crate::modules::movement::sneak::packet()) {
        let crouching = host.living(user).and_then(|l| l.dimensions_for_pose(host, mod_api::Pose::Crouching));
        return crouching.map(|d| d[2]).or(Some(1.27));
    }
    user.eye_height(host)
}

/// `getYRot(tickDelta)` and `getXRot(tickDelta)`.
fn rotation(host: &dyn ClientHost, user: EntityRef, me: bool, partial: f32) -> (f64, f64) {
    if me && let Some((yaw, pitch)) = crate::interact::server_rotation() {
        return (f64::from(yaw), f64::from(pitch));
    }
    let now = user.rotation(host).unwrap_or_default();
    let old = user.previous_rotation(host).unwrap_or(now);
    let yaw = old[0] + crate::interact::wrap_degrees(now[0] - old[0]) * partial;
    let pitch = old[1] + (now[1] - old[1]) * partial;
    (f64::from(yaw), f64::from(pitch))
}

/// A stack's component: the patch's value, else the item's default.
fn component(host: &dyn ClientHost, stack: &ItemStack, id: &str) -> Option<Tag> {
    if let Some(patch) = stack.components() {
        let patch = patch.as_nbt();
        if patch.contains_key(&format!("!{id}").as_str().into()) {
            return None;
        }
        if let Some(v) = patch.get(&id.into()) {
            return Some(v.clone());
        }
    }
    host.item_default_component(stack.item(), id)
}

fn enchantment(host: &dyn ClientHost, stack: &ItemStack, id: &str) -> u32 {
    let Some(Tag::Compound(mut map)) = component(host, stack, "minecraft:enchantments") else { return 0 };
    if let Some(Tag::Compound(levels)) = map.get(&"levels".into()) {
        map = levels.clone();
    }
    match map.get(&id.into()) {
        Some(Tag::Int(v)) => (*v).max(0) as u32,
        Some(Tag::Byte(v)) => (*v).max(0) as u32,
        _ => 0,
    }
}

/// `CrossbowItem.getShootingPower`, and whether a rocket is loaded.
fn crossbow(host: &dyn ClientHost, stack: &ItemStack) -> (f32, bool) {
    let rocket = component(host, stack, "minecraft:charged_projectiles")
        .is_some_and(|t| format!("{t:?}").contains("minecraft:firework_rocket"));
    (if rocket { 1.6 } else { 3.15 }, rocket)
}

#[derive(Default)]
struct Path {
    points: Vec<[f64; 3]>,
    start: usize,
    last: Option<[f64; 3]>,
    /// The quad on the block hit: centre and face.
    quad: Option<([f64; 3], mod_api::BlockFace)>,
    entities: Vec<EntityRef>,
}

struct Trajectories {
    items: Setting<Vec<String>>,
    other_players: Setting<bool>,
    fired: Setting<bool>,
    ignore_wither_skulls: Setting<bool>,
    accurate: Setting<bool>,
    steps: Setting<i32>,
    ignore_first: Setting<i32>,
    mode: Setting<ShapeMode>,
    side: Setting<Color>,
    line: Setting<Color>,
    position_box: Setting<bool>,
    box_size: Setting<f64>,
    position_side: Setting<Color>,
    position_line: Setting<Color>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "trajectories", "Predicts the trajectory of throwable items."),
        Trajectories::new,
    );
}

impl Trajectories {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let r = settings.group("Render");
        let items = g.add(list(ListOf::Item, "items", "Items to display trajectories for.", &ITEMS).filter(crate::filters::projectile));
        let other_players = g.add(boolean("other-players", "Calculates trajectories for other players.", true));
        let fired =
            g.add(boolean("fired-projectiles", "Calculates trajectories for already fired projectiles.", false));
        let f = fired.clone();
        let ignore_wither_skulls = g.add(
            boolean("ignore-wither-skulls", "Whether to ignore fired wither skulls.", false).visible(move || f.get()),
        );
        let accurate = g.add(boolean("accurate", "Whether or not to calculate more accurate.", false));
        let steps = g.add(
            int("simulation-steps", "How many steps to simulate projectiles. Zero for no limit", 500).slider_max(5000),
        );
        let ignore_first = r.add(
            int(
                "ignore-rendering-first-ticks",
                "Ignores rendering the first given ticks, to make the rest of the path more visible.",
                3,
            )
            .min(0.0),
        );
        let mode = r.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both));
        let side = r.add(color("side-color", "The side color.", rgba(255, 150, 0, 35)));
        let line = r.add(color("line-color", "The line color.", rgba(255, 150, 0, 255)));
        let position_box = r.add(boolean(
            "render-position-boxes",
            "Renders the actual position the projectile will be at each tick along it's trajectory.",
            false,
        ));
        let p = position_box.clone();
        let box_size = r.add(
            double("position-box-size", "The size of the box drawn at the simulated positions.", 0.02)
                .slider_min(0.01)
                .slider_max(0.1)
                .visible(move || p.get()),
        );
        let p = position_box.clone();
        let position_side =
            r.add(color("position-side-color", "The side color.", rgba(255, 150, 0, 35)).visible(move || p.get()));
        let p = position_box.clone();
        let position_line =
            r.add(color("position-line-color", "The line color.", rgba(255, 150, 0, 255)).visible(move || p.get()));
        Trajectories {
            items,
            other_players,
            fired,
            ignore_wither_skulls,
            accurate,
            steps,
            ignore_first,
            mode,
            side,
            line,
            position_box,
            box_size,
            position_side,
            position_line,
        }
    }

    /// `set(user, itemStack, angleOffset, accurate, tickDelta)`.
    fn held(&self, host: &dyn ClientHost, user: EntityRef, stack: &ItemStack, angle: f64, partial: f32) -> Option<Simulator> {
        let me = utils::player_entity(host) == Some(user);
        let id = item_id(host, stack)?;
        let data = match id.strip_prefix("minecraft:").unwrap_or(id) {
            "bow" => {
                let ticks = if me { host.local_item_use().map_or(0, |u| u.ticks_used) } else { crate::mobs::ticks_using_item(user) };
                let t = ticks as f32 / 20.0;
                let mut charge = ((t * t + t * 2.0) / 3.0).min(1.0);
                if charge <= 0.1 {
                    if !me {
                        return None;
                    }
                    charge = 1.0;
                }
                Motion { power: charge * 3.0, ..ARROW }
            }
            "crossbow" => {
                let (speed, rocket) = crossbow(host, stack);
                Motion { power: speed, ..if rocket { FIREWORK_ROCKET } else { ARROW } }
            }
            "wind_charge" => WIND_CHARGE,
            "trident" => TRIDENT,
            "snowball" | "egg" | "brown_egg" | "blue_egg" | "ender_pearl" => EGG,
            "experience_bottle" => EXPERIENCE_BOTTLE,
            "splash_potion" | "lingering_potion" => POTION,
            "fishing_rod" => return self.bobber(host, user, partial),
            _ => return None,
        };
        let mut pos = utils::lerped_position(host, user, partial)?;
        pos[1] += eye_height(host, user, me)? - f64::from(0.1f32);
        let (yaw, pitch) = rotation(host, user, me, partial);
        let direction = if angle == 0.0 {
            let (y, p) = (yaw.to_radians(), pitch.to_radians());
            [-y.sin() * p.cos(), -(pitch + data.roll).to_radians().sin(), y.cos() * p.cos()]
        } else {
            // the view vector turned around the up vector
            let [own_yaw, own_pitch] = user.rotation(host)?.map(f64::from);
            let axis = view_vector(own_yaw, own_pitch - 90.0);
            let v = view_vector(own_yaw, own_pitch);
            let (s, c) = angle.sin_cos();
            let dot = axis[0] * v[0] + axis[1] * v[1] + axis[2] * v[2];
            let cross = [
                axis[1] * v[2] - axis[2] * v[1],
                axis[2] * v[0] - axis[0] * v[2],
                axis[0] * v[1] - axis[1] * v[0],
            ];
            std::array::from_fn(|a| v[a] * c + cross[a] * s + axis[a] * dot * (1.0 - c))
        };
        let length = direction.iter().map(|d| d * d).sum::<f64>().sqrt();
        let mut velocity = direction.map(|d| d / length * f64::from(data.power));
        if self.accurate.get() {
            let v = user.velocity(host).unwrap_or_default();
            // a client's own player has the flag elsewhere
            let own = utils::me(host) == Some(user);
            let on_ground = if own { host.local_is_on_ground() } else { user.on_ground(host) == Some(true) };
            velocity[0] += v[0];
            velocity[1] += if on_ground { 0.0 } else { v[1] };
            velocity[2] += v[2];
        }
        let mut sim = Simulator::start(data, pos, velocity);
        sim.wind_charge = id == "minecraft:wind_charge";
        if id == "minecraft:crossbow" && data.order == Order::Arrow {
            sim.pierce = enchantment(host, stack, "minecraft:piercing");
        }
        Some(sim)
    }

    /// `setFishingBobber`.
    fn bobber(&self, host: &dyn ClientHost, user: EntityRef, partial: f32) -> Option<Simulator> {
        let me = utils::player_entity(host) == Some(user);
        let (yaw, pitch) = rotation(host, user, me, partial);
        let (yaw, pitch) = (yaw as f32, pitch as f32);
        let h = f64::from(-yaw * 0.017453292 - std::f32::consts::PI).cos();
        let i = f64::from(-yaw * 0.017453292 - std::f32::consts::PI).sin();
        let j = -f64::from(-pitch * 0.017453292).cos();
        let k = f64::from(-pitch * 0.017453292).sin();
        let mut pos = utils::lerped_position(host, user, partial)?;
        pos[0] -= i * 0.3;
        pos[1] += eye_height(host, user, me)?;
        pos[2] -= h * 0.3;
        let velocity = [-i, (-(k / j)).clamp(-5.0, 5.0), -h];
        let length = velocity.iter().map(|v| v * v).sum::<f64>().sqrt();
        let scale = 0.6 / length + 0.5;
        Some(Simulator::start(FISHING_BOBBER, pos, velocity.map(|v| v * scale)))
    }

    /// `set(entity)`: an already fired projectile.
    fn flying(host: &dyn ClientHost, e: EntityRef) -> Option<Simulator> {
        let kind = utils::kind(host, e);
        let data = match kind.strip_prefix("minecraft:").unwrap_or(&kind) {
            "arrow" | "spectral_arrow" => ARROW,
            "trident" => TRIDENT,
            "ender_pearl" | "snowball" | "egg" => EGG,
            "experience_bottle" => EXPERIENCE_BOTTLE,
            "splash_potion" | "lingering_potion" => POTION,
            "wind_charge" | "breeze_wind_charge" => WIND_CHARGE,
            "fireball" | "dragon_fireball" => Motion { width: 1.0, ..EXPLOSIVE },
            "small_fireball" | "wither_skull" => EXPLOSIVE,
            "llama_spit" => LLAMA_SPIT,
            _ => return None,
        };
        let velocity = e.velocity(host)?;
        // one stuck in the ground doesn't move
        if data.order == Order::Arrow && velocity.iter().all(|v| v.abs() < 1.0e-6) {
            return None;
        }
        let mut sim = Simulator::start(data, e.position(host)?, velocity);
        sim.wind_charge = kind.ends_with("wind_charge");
        if e.no_gravity(host) == Some(true) {
            sim.data.gravity = 0.0;
        }
        sim.tick_count = e.tick_count(host).unwrap_or(0);
        sim.tick_touching_water(host);
        Some(sim)
    }

    /// `Path.calculate`.
    fn calculate(&self, host: &dyn ClientHost, mut sim: Simulator, start: Option<[f64; 3]>) -> Path {
        let mut path = Path { last: start, ..Path::default() };
        let me = utils::player_entity(host);
        path.points.push(sim.pos);
        let steps = match self.steps.get() {
            n if n > 0 => n,
            // "no limit" still has to end within a frame
            _ => 100_000,
        };
        for _ in 0..steps {
            let step = sim.tick(host, me);
            if let Some((location, face)) = step.block {
                path.quad = Some((location, face));
                path.points.push(location);
            }
            let count = step.entities.len();
            for (i, (entity, location)) in step.entities.into_iter().enumerate() {
                path.entities.push(entity);
                if step.stop && i + 1 == count {
                    path.points.push(location);
                }
            }
            if step.stop {
                break;
            }
            path.points.push(sim.pos);
        }
        path
    }

    fn render_path(&self, host: &dyn ClientHost, r: &mut Renderer3D, mut path: Path, partial: f32) {
        let (side, line, mode) = (self.side.get(), self.line.get(), self.mode.get());
        for &point in path.points.iter().skip(path.start) {
            if let Some(last) = path.last {
                r.line(last, point, line);
                if self.position_box.get() {
                    let s = self.box_size.get();
                    r.boxed(
                        point.map(|p| p - s),
                        point.map(|p| p + s),
                        self.position_side.get(),
                        self.position_line.get(),
                        mode,
                        0,
                    );
                }
            }
            path.last = Some(point);
        }
        if let Some(([x, y, z], face)) = path.quad {
            use mod_api::BlockFace as F;
            let q = 0.25;
            let corners = match face {
                F::Up | F::Down => [[x - q, y, z - q], [x - q, y, z + q], [x + q, y, z + q], [x + q, y, z - q]],
                F::North | F::South => [[x - q, y - q, z], [x - q, y + q, z], [x + q, y + q, z], [x + q, y - q, z]],
                _ => [[x, y - q, z - q], [x, y + q, z - q], [x, y + q, z + q], [x, y - q, z + q]],
            };
            r.side(corners, side, line, mode);
        }
        for entity in path.entities {
            let (Some(now), Some(bounds)) = (entity.position(host), entity.bounding_box(host)) else { continue };
            let old = entity.previous_position(host).unwrap_or(now);
            let offset: [f64; 3] = std::array::from_fn(|a| (now[a] - old[a]) * f64::from(partial));
            let at = |c: [f64; 3]| std::array::from_fn(|a| c[a] + offset[a]);
            r.boxed(at(bounds[0]), at(bounds[1]), side, line, mode, 0);
        }
    }
}

impl Behaviour for Trajectories {
    fn render_3d(&mut self, _: &Module, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let partial = if host.tick_rate().is_some_and(|t| t.frozen) { 1.0 } else { event.view.partial_tick };
        let me = utils::player_entity(host);
        let items = self.items.get();
        let mut r = Renderer3D::default();
        for user in utils::entities(host) {
            if utils::kind(host, user) != "minecraft:player" || (!self.other_players.get() && Some(user) != me) {
                continue;
            }
            let held = |hand| {
                let slot = if hand == Hand::Main { mod_api::EquipmentSlot::MainHand } else { mod_api::EquipmentSlot::OffHand };
                crate::mobs::equipment(host, user, slot)
                    .filter(|s| s.count() > 0 && item_id(host, s).is_some_and(|id| items.iter().any(|i| i == id)))
            };
            let Some(stack) = held(Hand::Main).or_else(|| held(Hand::Off)) else { continue };
            let multishot = item_id(host, &stack) == Some("minecraft:crossbow")
                && enchantment(host, &stack, "minecraft:multishot") > 0;
            let angles: &[f64] = if multishot { &[0.0, MULTISHOT_OFFSET, -MULTISHOT_OFFSET] } else { &[0.0] };
            for &angle in angles {
                let Some(sim) = self.held(host, user, &stack, angle, partial) else { break };
                let mut path = self.calculate(host, sim, None);
                if Some(user) == me {
                    let ignore = self.ignore_first.get().max(0) as usize;
                    path.start = if path.points.len() <= ignore { 0 } else { ignore };
                }
                self.render_path(host, &mut r, path, partial);
            }
        }
        if self.fired.get() {
            for e in utils::entities(host) {
                if self.ignore_wither_skulls.get() && utils::kind(host, e) == "minecraft:wither_skull" {
                    continue;
                }
                // a trident on its way back with loyalty is left out
                if utils::kind(host, e) == "minecraft:trident" && crate::interact::mob_flags(e).is_some_and(|f| f.no_physics) {
                    continue;
                }
                let Some(sim) = Self::flying(host, e) else { continue };
                let start = utils::lerped_position(host, e, partial);
                let path = self.calculate(host, sim, start);
                self.render_path(host, &mut r, path, partial);
            }
        }
        r.flush(event.draw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_bounce_off_the_world_border() {
        let border = [-5.0, -5.0, 5.0, 5.0];
        let (at, face) = border_stop([4.0, 70.0, 0.0], [6.0, 70.5, 0.5], border).unwrap();
        assert!(face == mod_api::BlockFace::East && at[0] < 5.0 && at[0] > 4.9999 && at[1..] == [70.5, 0.5]);
        assert!(border_stop([4.0, 70.0, 0.0], [4.9, 70.0, 0.0], border).is_none());
        assert!(border_stop([6.0, 70.0, 0.0], [7.0, 70.0, 0.0], border).is_none());
        let mut arrow = Simulator::start(ARROW, [4.0, 70.0, 0.0], [2.0, 0.0, 1.0]);
        let step = arrow.hit_block(Some((at, face)), true);
        assert!(!step.stop && arrow.pos == at && arrow.velocity == [-0.2, 0.0, -0.1]);
        let mut egg = Simulator::start(EGG, [4.0, 70.0, 0.0], [2.0, 0.0, 1.0]);
        assert!(egg.hit_block(Some((at, face)), true).stop);
        assert!(FISHING_BOBBER.bounces() && !FIREWORK_ROCKET.bounces());
    }
}
