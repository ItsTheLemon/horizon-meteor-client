//! `systems.waypoints`: the waypoints of the world or server being played.
use crate::nbt::{Compound, Tag};
use crate::renderer::{Color, rgba};
use crate::settings::{Setting, Settings, block_pos, boolean, color, double, int, string};
use mod_api::ClientHost;
use std::cell::RefCell;
use std::hash::BuildHasher;
use std::rc::Rc;
use std::time::Instant;

crate::meteor_enum!(
    pub enum Dimension { Overworld => "Overworld", Nether => "Nether", End => "End" }
);
crate::meteor_enum!(
    pub enum NearAction { Disabled => "Disabled", Hide => "Hide", Delete => "Delete" }
);
// `BUILTIN_ICONS`, in the order Java's `ConcurrentHashMap` of textures gives them
crate::meteor_enum!(
    pub enum Icon { Square => "square", Diamond => "diamond", Star => "star", Skull => "skull", Circle => "circle", Triangle => "triangle" }
);

/// `PlayerUtils.getDimension`.
pub fn dimension(host: &dyn ClientHost) -> Dimension {
    dimension_of(host.client_session().client_level().and_then(|l| l.dimension().id(host)).as_deref())
}

pub fn dimension_of(level: Option<&str>) -> Dimension {
    match level {
        Some("minecraft:the_nether") => Dimension::Nether,
        Some("minecraft:the_end") => Dimension::End,
        _ => Dimension::Overworld,
    }
}

pub struct Waypoint {
    pub settings: Settings,
    pub name: Setting<String>,
    pub icon: Setting<Icon>,
    pub color: Setting<Color>,
    pub visible: Setting<bool>,
    pub max_visible: Setting<i32>,
    pub scale: Setting<f64>,
    pub pos: Setting<[i32; 3]>,
    pub dimension: Setting<Dimension>,
    pub opposite: Setting<bool>,
    pub near: Setting<NearAction>,
    pub near_distance: Setting<i32>,
    uuid: [i32; 4],
    created: Instant,
}

impl Default for Waypoint {
    fn default() -> Waypoint {
        let settings = Settings::default();
        let visual = settings.group("Visual");
        let position = settings.group("Position");
        let name = visual.add(string("name", "The name of the waypoint.", "Home"));
        let icon = visual.add(Icon::setting("icon", "The icon of the waypoint.", Icon::Square));
        let color = visual.add(color("color", "The color of the waypoint.", rgba(145, 61, 226, 255)));
        let visible = visual.add(boolean("visible", "Whether to show the waypoint.", true));
        let max_visible = visual.add(int("max-visible-distance", "How far away to render the waypoint.", 5000));
        let scale = visual.add(double("scale", "The scale of the waypoint.", 1.5));
        let pos = position.add(block_pos("location", "The location of the waypoint.", [0; 3]));
        let dimension = position.add(Dimension::setting("dimension", "Which dimension the waypoint is in.", Dimension::Overworld));
        let d = dimension.clone();
        let opposite = position.add(
            boolean("opposite-dimension", "Whether to show the waypoint in the opposite dimension.", true)
                .visible(move || d.get() != Dimension::End),
        );
        let near = position.add(NearAction::setting("action-when-near", "Action to be performed when the player is near.", NearAction::Disabled));
        let n = near.clone();
        let near_distance = position.add(
            int("action-when-near-distance", "How close you have to be for the action to be performed.", 8)
                .slider_min(0)
                .slider_max(32)
                .visible(move || n.get() != NearAction::Disabled),
        );
        let random = std::collections::hash_map::RandomState::new();
        let (a, b) = (random.hash_one(0), random.hash_one(1));
        let uuid = [(a >> 32) as i32, a as i32, (b >> 32) as i32, b as i32];
        Waypoint { settings, name, icon, color, visible, max_visible, scale, pos, dimension, opposite, near, near_distance, uuid, created: Instant::now() }
    }
}

impl Waypoint {
    /// `checkDimension`.
    pub fn shown_in(&self, here: Dimension) -> bool {
        let there = self.dimension.get();
        here == there || (self.opposite.get() && here != Dimension::End && there != Dimension::End)
    }

    /// `getPos`: in the other of the overworld and nether, at that one's scale.
    pub fn pos_in(&self, here: Dimension) -> [i32; 3] {
        let (there, p) = (self.dimension.get(), self.pos.get());
        if there == here {
            return p;
        }
        match there {
            Dimension::Overworld => [p[0] / 8, p[1], p[2] / 8],
            Dimension::Nether => [p[0].wrapping_mul(8), p[1], p[2].wrapping_mul(8)],
            Dimension::End => p,
        }
    }

    /// `actionWhenNearCheck`: not in the first second after it appears.
    pub fn near_enough(&self, distance: i32) -> bool {
        self.created.elapsed().as_millis() >= 1000 && self.near_distance.get() >= distance
    }

    fn to_tag(&self) -> Compound {
        let mut t = Compound::new();
        t.put("uuid", Tag::IntArray(self.uuid.to_vec()));
        t.put("settings", Tag::Compound(self.settings.to_tag()));
        t
    }

    fn from_tag(t: &Compound) -> Waypoint {
        let mut w = Waypoint::default();
        if let Some(Tag::IntArray(id)) = t.get("uuid")
            && let Ok(id) = <[i32; 4]>::try_from(id.as_slice())
        {
            w.uuid = id;
        }
        if let Some(s) = t.get("settings").and_then(Tag::as_compound) {
            w.settings.from_tag(s);
        }
        w
    }
}

#[derive(Default)]
struct Waypoints {
    /// The world the list belongs to; empty outside one, and then nothing is saved.
    world: String,
    list: Vec<Rc<Waypoint>>,
    version: u64,
}

thread_local! {
    static WAYPOINTS: RefCell<Waypoints> = RefCell::default();
}

fn file(world: &str) -> String {
    format!("waypoints/{world}")
}

/// `onGameJoined`, once the world has its name.
pub fn sync(host: &dyn ClientHost) {
    let world = crate::utils::file_world_name(host);
    if world.is_empty() || WAYPOINTS.with_borrow(|w| w.world == world) {
        return;
    }
    let list = super::read(&file(&world))
        .map(|t| from_list(&t))
        .unwrap_or_default();
    WAYPOINTS.with_borrow_mut(|w| {
        w.world = world;
        w.list = list;
        w.version += 1;
    });
}

pub fn leave() {
    WAYPOINTS.with_borrow_mut(|w| {
        w.world.clear();
        w.list.clear();
        w.version += 1;
    });
}

/// `toTag`, and the world's name for the file; `None` outside a world.
fn to_tag() -> Option<(String, Compound)> {
    let (world, tags) = WAYPOINTS.with_borrow(|w| (w.world.clone(), w.list.iter().map(|w| Tag::Compound(w.to_tag())).collect::<Vec<_>>()));
    if world.is_empty() {
        return None;
    }
    let mut t = Compound::new();
    t.put("waypoints", Tag::list(tags));
    Some((world, t))
}

pub fn save() {
    if let Some((world, t)) = to_tag() {
        super::write(&file(&world), &t);
    }
}

/// `save(folder)` of a profile.
pub fn save_in(folder: &str) {
    if let Some((world, t)) = to_tag() {
        super::write(&format!("{folder}/{world}"), &t);
    }
}

/// `load(folder)` of a profile.
pub fn load_from(folder: &str) {
    let world = WAYPOINTS.with_borrow(|w| w.world.clone());
    if world.is_empty() {
        return;
    }
    if let Some(t) = super::read(&format!("{folder}/{world}")) {
        let list = from_list(&t);
        WAYPOINTS.with_borrow_mut(|w| {
            w.list = list;
            w.version += 1;
        });
    }
}

fn from_list(t: &Compound) -> Vec<Rc<Waypoint>> {
    t.list("waypoints").iter().filter_map(Tag::as_compound).map(|c| Rc::new(Waypoint::from_tag(c))).collect()
}

pub fn all() -> Vec<Rc<Waypoint>> {
    WAYPOINTS.with_borrow(|w| w.list.clone())
}

pub fn version() -> u64 {
    WAYPOINTS.with_borrow(|w| w.version)
}

/// `add`: a waypoint already there is only saved.
pub fn add(waypoint: Rc<Waypoint>) {
    WAYPOINTS.with_borrow_mut(|w| {
        if !w.list.iter().any(|o| o.uuid == waypoint.uuid) {
            w.list.push(waypoint);
        }
        w.version += 1;
    });
    save();
}

pub fn remove_if(f: impl Fn(&Waypoint) -> bool) {
    let removed = WAYPOINTS.with_borrow_mut(|w| {
        let before = w.list.len();
        w.list.retain(|p| !f(p));
        let removed = before != w.list.len();
        if removed {
            w.version += 1;
        }
        removed
    });
    if removed {
        save();
    }
}

pub fn remove(waypoint: &Rc<Waypoint>) {
    remove_if(|o| o.uuid == waypoint.uuid);
}
