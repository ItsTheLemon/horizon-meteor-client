//! `systems.modules.render.blockesp`: `BlockESP`, `ESPChunk`, `ESPBlock`, `ESPGroup`,
//! `ESPBlockData` and `ESPBlockDataScreen`.
use crate::gui::textbox::text_box;
use crate::gui::widget::{Container, Cx, Table, Widget};
use crate::gui::{Page, controls};
use crate::module::{Behaviour, Category, Info, Module};
use crate::nbt::{Compound, Tag};
use crate::renderer::{Color, Renderer3D, ShapeMode, rgba};
use crate::settings::{
    BlockData, Generic, ListOf, Setting, Settings, Value, block_data, boolean, color, generic, list, name_to_title,
};
use mod_api::{BlockState, ClientHost};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

/// `ESPBlockData`.
#[derive(Clone, PartialEq)]
pub struct EspData {
    pub shape: ShapeMode,
    pub line: Color,
    pub side: Color,
    pub tracer: bool,
    pub tracer_color: Color,
    changed: bool,
}

impl Default for EspData {
    fn default() -> Self {
        EspData {
            shape: ShapeMode::Lines,
            line: rgba(0, 255, 200, 255),
            side: rgba(0, 255, 200, 25),
            tracer: true,
            tracer_color: rgba(0, 255, 200, 125),
            changed: false,
        }
    }
}

impl EspData {
    pub fn new(shape: ShapeMode, line: Color, side: Color, tracer: bool, tracer_color: Color) -> Self {
        EspData { shape, line, side, tracer, tracer_color, changed: false }
    }

    pub fn to_tag(&self) -> Compound {
        let mut t = Compound::new();
        t.put_str("shapeMode", match self.shape {
            ShapeMode::Lines => "Lines",
            ShapeMode::Sides => "Sides",
            ShapeMode::Both => "Both",
        });
        t.put("lineColor", Tag::Compound(self.line.to_tag()));
        t.put("sideColor", Tag::Compound(self.side.to_tag()));
        t.put_bool("tracer", self.tracer);
        t.put("tracerColor", Tag::Compound(self.tracer_color.to_tag()));
        t.put_bool("changed", self.changed);
        t
    }

    pub fn from_tag(t: &Compound) -> Self {
        if !t.contains("shapeMode") {
            return EspData::default();
        }
        let color = |key: &str| {
            Color::from_tag(&t.compound(key))
        };
        EspData {
            shape: match t.str_or("shapeMode", "") {
                "Sides" => ShapeMode::Sides,
                "Both" => ShapeMode::Both,
                _ => ShapeMode::Lines,
            },
            line: color("lineColor"),
            side: color("sideColor"),
            tracer: t.bool_or("tracer", false),
            tracer_color: color("tracerColor"),
            changed: t.bool_or("changed", false),
        }
    }

    fn rainbow(&mut self, rgb: [i32; 3]) {
        for c in [&mut self.line, &mut self.side, &mut self.tracer_color] {
            c.update_rainbow(rgb);
        }
    }
}

const FO: u32 = 1 << 1;
const FO_RI: u32 = 1 << 2;
const RI: u32 = 1 << 3;
const BA_RI: u32 = 1 << 4;
const BA: u32 = 1 << 5;
const BA_LE: u32 = 1 << 6;
const LE: u32 = 1 << 7;
const FO_LE: u32 = 1 << 8;
const TO: u32 = 1 << 9;
const TO_FO: u32 = 1 << 10;
const TO_BA: u32 = 1 << 11;
const TO_RI: u32 = 1 << 12;
const TO_LE: u32 = 1 << 13;
const BO: u32 = 1 << 14;
const BO_FO: u32 = 1 << 15;
const BO_BA: u32 = 1 << 16;
const BO_RI: u32 = 1 << 17;
const BO_LE: u32 = 1 << 18;
const SIDES: [(u32, [i32; 3]); 6] =
    [(FO, [0, 0, 1]), (BA, [0, 0, -1]), (LE, [-1, 0, 0]), (RI, [1, 0, 0]), (TO, [0, 1, 0]), (BO, [0, -1, 0])];
const DIAGONALS: [(u32, [i32; 3]); 12] = [
    (FO_RI, [1, 0, 1]),
    (BA_RI, [1, 0, -1]),
    (BA_LE, [-1, 0, -1]),
    (FO_LE, [-1, 0, 1]),
    (TO_FO, [0, 1, 1]),
    (TO_BA, [0, 1, -1]),
    (TO_RI, [1, 1, 0]),
    (TO_LE, [-1, 1, 0]),
    (BO_FO, [0, -1, 1]),
    (BO_BA, [0, -1, -1]),
    (BO_RI, [1, -1, 0]),
    (BO_LE, [-1, -1, 0]),
];
/// Chunks searched per tick (Java searches them on a worker thread).
const PER_TICK: usize = 3;

struct EspBlock {
    id: Rc<str>,
    /// The outline's bounds inside the block.
    bounds: [f64; 6],
    neighbours: u32,
    group: usize,
}

#[derive(Default)]
struct Group {
    id: Rc<str>,
    members: HashSet<[i32; 3]>,
    sum: [f64; 3],
}

type Chunk = HashMap<[i32; 3], EspBlock>;

struct BlockEsp {
    blocks: Setting<Vec<String>>,
    default_config: Setting<Generic>,
    configs: Setting<BlockData>,
    tracers: Setting<bool>,
    chunks: HashMap<[i32; 2], Chunk>,
    searched: HashSet<[i32; 2]>,
    queue: VecDeque<[i32; 2]>,
    changed: Vec<[i32; 3]>,
    groups: HashMap<usize, Group>,
    next_group: usize,
    searching: Vec<String>,
    dimension: String,
    data: HashMap<String, EspData>,
    default: EspData,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "block-esp", "Renders specified blocks through walls.").aliases(&["search"]),
        BlockEsp::new,
    );
}

fn at(pos: [i32; 3], d: [i32; 3]) -> [i32; 3] {
    [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]]
}

fn chunk_of(pos: [i32; 3]) -> [i32; 2] {
    [pos[0] >> 4, pos[2] >> 4]
}

fn bounds(host: &dyn ClientHost, state: BlockState) -> [f64; 6] {
    host.state_outline(state)
        .unwrap_or_default()
        .iter()
        .map(|b| b.map(f64::from))
        .reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2]), a[3].max(b[3]), a[4].max(b[4]), a[5].max(b[5])])
        .unwrap_or([0.0, 0.0, 0.0, 1.0, 1.0, 1.0])
}

impl BlockEsp {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let blocks = g.add(list(ListOf::Block, "blocks", "Blocks to search for.", &[]));
        let default_config =
            g.add(generic("default-block-config", "Default block config.", Generic(EspData::default().to_tag())));
        let configs = g.add(block_data("block-configs", "Config for each block."));
        let tracers = g.add(boolean("tracers", "Render tracer lines.", false));
        BlockEsp {
            blocks,
            default_config,
            configs,
            tracers,
            chunks: HashMap::new(),
            searched: HashSet::new(),
            queue: VecDeque::new(),
            changed: Vec::new(),
            groups: HashMap::new(),
            next_group: 0,
            searching: Vec::new(),
            dimension: String::new(),
            data: HashMap::new(),
            default: EspData::default(),
        }
    }

    fn clear(&mut self) {
        self.chunks.clear();
        self.searched.clear();
        self.queue.clear();
        self.changed.clear();
        self.groups.clear();
    }

    /// `ESPChunk.searchChunk`, then the block updates of it and its neighbours.
    fn search(&mut self, host: &dyn ClientHost, chunk: mod_api::ChunkRef) {
        let [cx, cz] = chunk.pos();
        self.drop_chunk([cx, cz]);
        let Some(level) = host.client_session().client_level() else { return };
        let Some((min, _)) = level.height(host) else { return };
        let mut found = Vec::new();
        for section in chunk.sections(host).unwrap_or_default() {
            let wanted: Vec<bool> = section
                .block_palette
                .iter()
                .map(|s| self.searching.iter().any(|b| b == s.split('[').next().unwrap_or(s)))
                .collect();
            if !wanted.contains(&true) {
                continue;
            }
            for (i, &p) in section.blocks.iter().enumerate() {
                if wanted.get(p as usize) == Some(&true) {
                    let (x, z, y) = ((i & 15) as i32, ((i >> 4) & 15) as i32, (i >> 8) as i32);
                    let pos = [cx * 16 + x, section.y as i32 * 16 + y, cz * 16 + z];
                    if pos[1] >= min {
                        found.push(pos);
                    }
                }
            }
        }
        if found.is_empty() {
            return;
        }
        for &pos in &found {
            self.insert(host, pos);
        }
        for d in [[0, 0], [-1, 0], [1, 0], [0, -1], [0, 1]] {
            let key = [cx + d[0], cz + d[1]];
            let all: Vec<[i32; 3]> = self.chunks.get(&key).map(|c| c.keys().copied().collect()).unwrap_or_default();
            for pos in all {
                self.update(host, pos);
            }
        }
    }

    fn drop_chunk(&mut self, key: [i32; 2]) {
        let Some(chunk) = self.chunks.remove(&key) else { return };
        for (pos, block) in chunk {
            self.leave(block.group, pos);
        }
    }

    /// `ESPChunk.add` without the update.
    fn insert(&mut self, host: &dyn ClientHost, pos: [i32; 3]) {
        let Some(state) = host.client_session().client_level().and_then(|l| l.block_state(host, pos)) else { return };
        let block = EspBlock { id: state.block().id(host).into(), bounds: bounds(host, state), neighbours: 0, group: usize::MAX };
        if let Some(old) = self.chunks.entry(chunk_of(pos)).or_default().insert(pos, block) {
            self.leave(old.group, pos);
        }
    }

    /// `ESPBlock.update`.
    fn update(&mut self, host: &dyn ClientHost, pos: [i32; 3]) {
        let Some(level) = host.client_session().client_level() else { return };
        let Some(state) = level.block_state(host, pos) else { return };
        let id: Rc<str> = state.block().id(host).into();
        let own = bounds(host, state);
        let mut neighbours = 0;
        for (bit, d) in SIDES {
            let Some(other) = level.block_state(host, at(pos, d)) else { continue };
            if other.block().id(host) != *id {
                continue;
            }
            let theirs = bounds(host, other);
            let axis = if d[0] != 0 { 0 } else if d[1] != 0 { 1 } else { 2 };
            let positive = d[0] + d[1] + d[2] > 0;
            let touches = if positive {
                own[axis + 3] == 1.0 && theirs[axis] == 0.0
            } else {
                own[axis] == 0.0 && theirs[axis + 3] == 1.0
            };
            if touches {
                neighbours |= bit;
            }
        }
        for (bit, d) in DIAGONALS {
            if level.block_state(host, at(pos, d)).is_some_and(|o| o.block().id(host) == *id) {
                neighbours |= bit;
            }
        }
        let Some(block) = self.chunks.get_mut(&chunk_of(pos)).and_then(|c| c.get_mut(&pos)) else { return };
        block.id = id;
        block.bounds = own;
        block.neighbours = neighbours;
        if block.group == usize::MAX {
            self.assign_group(pos);
        }
    }

    fn get(&self, pos: [i32; 3]) -> Option<&EspBlock> {
        self.chunks.get(&chunk_of(pos))?.get(&pos)
    }

    fn assign_group(&mut self, pos: [i32; 3]) {
        let Some(block) = self.get(pos) else { return };
        let (neighbours, id) = (block.neighbours, block.id.clone());
        let mut first = None;
        for (bit, d) in SIDES {
            if neighbours & bit != bit {
                continue;
            }
            let Some(group) = self.get(at(pos, d)).map(|n| n.group).filter(|g| *g != usize::MAX) else { continue };
            match first {
                None => first = Some(group),
                Some(f) if f != group => self.merge(f, group),
                Some(_) => {}
            }
        }
        let group = first.unwrap_or_else(|| {
            self.next_group += 1;
            self.groups.insert(self.next_group, Group { id, ..Group::default() });
            self.next_group
        });
        self.join(group, pos);
    }

    fn join(&mut self, group: usize, pos: [i32; 3]) {
        let Some(g) = self.groups.get_mut(&group) else { return };
        if g.members.insert(pos) {
            for a in 0..3 {
                g.sum[a] += f64::from(pos[a]);
            }
        }
        if let Some(b) = self.chunks.get_mut(&chunk_of(pos)).and_then(|c| c.get_mut(&pos)) {
            b.group = group;
        }
    }

    fn leave(&mut self, group: usize, pos: [i32; 3]) {
        let Some(g) = self.groups.get_mut(&group) else { return };
        if g.members.remove(&pos) {
            for a in 0..3 {
                g.sum[a] -= f64::from(pos[a]);
            }
        }
        if g.members.is_empty() {
            self.groups.remove(&group);
        }
    }

    fn merge(&mut self, into: usize, from: usize) {
        let Some(g) = self.groups.remove(&from) else { return };
        for pos in g.members {
            self.join(into, pos);
        }
    }

    /// `ESPGroup.trySplit`: the group of a removed block falls into its connected parts.
    fn split(&mut self, group: usize) {
        let Some(g) = self.groups.get(&group) else { return };
        let id = g.id.clone();
        let mut left: HashSet<[i32; 3]> = g.members.clone();
        let mut first = true;
        while let Some(&start) = left.iter().next() {
            left.remove(&start);
            let mut part = vec![start];
            let mut i = 0;
            while i < part.len() {
                let pos = part[i];
                i += 1;
                let neighbours = self.get(pos).map_or(0, |b| b.neighbours);
                for (bit, d) in SIDES {
                    let next = at(pos, d);
                    if neighbours & bit == bit && left.remove(&next) {
                        part.push(next);
                    }
                }
            }
            if first {
                first = false;
                continue;
            }
            self.next_group += 1;
            let new = self.next_group;
            self.groups.insert(new, Group { id: id.clone(), ..Group::default() });
            for pos in part {
                self.leave(group, pos);
                self.join(new, pos);
            }
        }
    }

    /// `onBlockUpdate`, for one changed position.
    fn block_update(&mut self, host: &dyn ClientHost, pos: [i32; 3]) {
        let Some(state) = host.client_session().client_level().and_then(|l| l.block_state(host, pos)) else { return };
        let id = state.block().id(host);
        let is_wanted = self.searching.contains(&id);
        let was = self.get(pos).is_some();
        let around = |esp: &mut Self| {
            for x in -1..2 {
                for z in -1..2 {
                    for y in -1..2 {
                        if (x, y, z) != (0, 0, 0) && esp.get(at(pos, [x, y, z])).is_some() {
                            esp.update(host, at(pos, [x, y, z]));
                        }
                    }
                }
            }
        };
        if is_wanted && !was {
            self.insert(host, pos);
            self.update(host, pos);
            around(self);
        } else if !is_wanted && was {
            let Some(old) = self.chunks.get_mut(&chunk_of(pos)).and_then(|c| c.remove(&pos)) else { return };
            self.leave(old.group, pos);
            around(self);
            self.split(old.group);
        }
    }

    fn data_of(&self, id: &str) -> &EspData {
        self.data.get(id).unwrap_or(&self.default)
    }

    /// The settings' colours, with the rainbow ones at this frame's hue.
    fn refresh(&mut self) {
        let rgb = crate::rainbow_rgb();
        self.default = EspData::from_tag(&self.default_config.get().0);
        self.default.rainbow(rgb);
        self.data = self
            .configs
            .get()
            .0
            .0
            .iter()
            .filter_map(|(k, v): &(String, Tag)| {
                let mut data = EspData::from_tag(v.as_compound()?);
                data.rainbow(rgb);
                Some((k.clone(), data))
            })
            .collect();
    }

    fn render_block(&self, r: &mut Renderer3D, pos: [i32; 3], block: &EspBlock) {
        let data = self.data_of(&block.id);
        let [x, y, z] = pos.map(f64::from);
        let b = block.bounds;
        let (x1, y1, z1, x2, y2, z2) = (x + b[0], y + b[1], z + b[2], x + b[3], y + b[4], z + b[5]);
        let (mode, line, side) = (data.shape, data.line, data.side);
        let n = block.neighbours;
        if n == 0 {
            r.boxed([x1, y1, z1], [x2, y2, z2], side, line, mode, 0);
            return;
        }
        let has = |bit: u32| n & bit == bit;
        if mode.lines() {
            // vertical edges: where one side face is open, or an inner corner
            for (a, c, corner, from) in [
                (LE, BA, BA_LE, [x1, z1]),
                (LE, FO, FO_LE, [x1, z2]),
                (RI, BA, BA_RI, [x2, z1]),
                (RI, FO, FO_RI, [x2, z2]),
            ] {
                if (!has(a) && !has(c)) || (has(a) && has(c) && !has(corner)) {
                    r.line([from[0], y1, from[1]], [from[0], y2, from[1]], line);
                }
            }
            for (face, vertical, corner, from, to) in [
                (BA, BO, BO_BA, [x1, y1, z1], [x2, y1, z1]),
                (FO, BO, BO_FO, [x1, y1, z2], [x2, y1, z2]),
                (BA, TO, TO_BA, [x1, y2, z1], [x2, y2, z1]),
                (FO, TO, TO_FO, [x1, y2, z2], [x2, y2, z2]),
                (LE, BO, BO_LE, [x1, y1, z1], [x1, y1, z2]),
                (RI, BO, BO_RI, [x2, y1, z1], [x2, y1, z2]),
                (LE, TO, TO_LE, [x1, y2, z1], [x1, y2, z2]),
                (RI, TO, TO_RI, [x2, y2, z1], [x2, y2, z2]),
            ] {
                if (!has(face) && !has(vertical)) || (!has(face) && has(corner)) {
                    r.line(from, to, line);
                }
            }
        }
        if mode.sides() {
            if !has(BO) {
                r.quad_horizontal(x1, y1, z1, x2, z2, side);
            }
            if !has(TO) {
                r.quad_horizontal(x1, y2, z1, x2, z2, side);
            }
            if !has(FO) {
                r.quad_vertical([x1, y1, z2], [x2, y2, z2], side);
            }
            if !has(BA) {
                r.quad_vertical([x1, y1, z1], [x2, y2, z1], side);
            }
            if !has(RI) {
                r.quad_vertical([x2, y1, z1], [x2, y2, z2], side);
            }
            if !has(LE) {
                r.quad_vertical([x1, y1, z1], [x1, y2, z2], side);
            }
        }
    }
}

impl Behaviour for BlockEsp {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.clear();
    }

    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.clear();
    }

    fn info_string(&self) -> Option<String> {
        Some(format!("{} groups", self.groups.len()))
    }

    fn block_changed(&mut self, _: &Module, _: &dyn ClientHost, pos: [i32; 3]) {
        self.changed.push(pos);
    }

    fn chunk_load(&mut self, _: &Module, _: &dyn ClientHost, chunk: [i32; 2]) {
        self.searched.remove(&chunk);
    }

    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let host: &dyn ClientHost = host;
        let Some(level) = host.client_session().client_level() else { return };
        let dimension = level.dimension().id(host).unwrap_or_default();
        let wanted = self.blocks.get();
        if wanted != self.searching || dimension != self.dimension {
            self.clear();
            self.searching = wanted;
            self.dimension = dimension;
        }
        self.refresh();
        let loaded: HashMap<[i32; 2], mod_api::ChunkRef> =
            level.loaded_chunks(host).unwrap_or_default().into_iter().map(|c| (c.pos(), c)).collect();
        let gone: Vec<[i32; 2]> = self.searched.iter().filter(|k| !loaded.contains_key(*k)).copied().collect();
        for key in gone {
            self.searched.remove(&key);
            self.drop_chunk(key);
        }
        if self.searching.is_empty() {
            return;
        }
        for &key in loaded.keys() {
            if !self.searched.contains(&key) && !self.queue.contains(&key) {
                self.queue.push_back(key);
            }
        }
        let mut done = 0;
        while done < PER_TICK {
            let Some(key) = self.queue.pop_front() else { break };
            if let Some(&chunk) = loaded.get(&key) {
                self.search(host, chunk);
                self.searched.insert(key);
                done += 1;
            }
        }
        for pos in std::mem::take(&mut self.changed) {
            if self.searched.contains(&chunk_of(pos)) {
                self.block_update(host, pos);
            }
        }
    }

    fn render_3d(&mut self, _: &Module, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let mut r = Renderer3D::default();
        for chunk in self.chunks.values() {
            for (&pos, block) in chunk {
                self.render_block(&mut r, pos, block);
            }
        }
        if self.tracers.get() {
            let center = crate::utils::screen_center(host, &event.view);
            for group in self.groups.values() {
                let data = self.data_of(&group.id);
                if data.tracer && !group.members.is_empty() {
                    let n = group.members.len() as f64;
                    r.line(center, group.sum.map(|s| s / n + 0.5), data.tracer_color);
                }
            }
        }
        r.flush(event.draw);
    }
}

/// `ESPBlockDataScreen`: edits one data compound, `put` hearing every change.
pub fn data_page(current: Rc<dyn Fn() -> EspData>, put: Rc<dyn Fn(EspData)>) -> Page {
    crate::gui::settings_ui::window_page("Configure Block".to_owned(), move |th, win, view| {
        let data = current();
        let settings = Settings::default();
        let general = settings.default_group();
        let tracer_group = settings.group("Tracer");
        let change = {
            let (current, put) = (current.clone(), put.clone());
            Rc::new(move |f: &dyn Fn(&mut EspData)| {
                let before = current();
                let mut after = before.clone();
                f(&mut after);
                if after != before {
                    after.changed = true;
                    put(after);
                }
            })
        };
        let c = change.clone();
        let shape = general.add(
            ShapeMode::setting("shape-mode", "How the shape is rendered.", ShapeMode::Lines)
                .on_changed(move |v| c(&|d| d.shape = *v)),
        );
        let c = change.clone();
        let line = general.add(
            color("line-color", "Color of lines.", rgba(0, 255, 200, 255)).on_changed(move |v| c(&|d| d.line = *v)),
        );
        let c = change.clone();
        let side = general.add(
            color("side-color", "Color of sides.", rgba(0, 255, 200, 25)).on_changed(move |v| c(&|d| d.side = *v)),
        );
        let c = change.clone();
        let tracer = tracer_group.add(
            boolean("tracer", "If tracer line is allowed to this block.", true)
                .on_changed(move |v| c(&|d| d.tracer = *v)),
        );
        let c = change.clone();
        let tracer_color = tracer_group.add(
            color("tracer-color", "Color of tracer line.", rgba(0, 255, 200, 125))
                .on_changed(move |v| c(&|d| d.tracer_color = *v)),
        );
        shape.set(data.shape);
        line.set(data.line);
        side.set(data.side);
        tracer.set(data.tracer);
        tracer_color.set(data.tracer_color);
        view.add(crate::gui::settings_ui::settings_widget(th, &settings, win)).expand_x();
    })
}

/// The page of `default-block-config`.
pub fn default_page(setting: Setting<Generic>) -> Page {
    let (get, set) = (setting.clone(), setting);
    data_page(
        Rc::new(move || EspData::from_tag(&get.get().0)),
        Rc::new(move |d| {
            set.set(Generic(d.to_tag()));
        }),
    )
}

/// The page of one block's entry in `block-configs`, a copy of the default until first changed.
fn block_page(id: String, configs: Setting<BlockData>, default: Setting<Generic>) -> Page {
    let (c, d, key) = (configs.clone(), default, id.clone());
    data_page(
        Rc::new(move || {
            c.get().0.get(&key).and_then(Tag::as_compound).map_or_else(|| EspData::from_tag(&d.get().0), EspData::from_tag)
        }),
        Rc::new(move |data| {
            let mut all = configs.get();
            all.0.put(&id, Tag::Compound(data.to_tag()));
            configs.set(all);
        }),
    )
}

/// `BlockDataSettingScreen`: every block with its item and name, the changed ones first, each with edit and reset.
pub fn configs_page(host: &dyn ClientHost, configs: Setting<BlockData>, default: Setting<Generic>) -> Page {
    use crate::gui::pickers;
    let filter: Rc<RefCell<String>> = Rc::default();
    let rows = Rc::new(pickers::every_block(host));
    crate::gui::settings_ui::window_page("Configure Blocks".to_owned(), move |_, _, view| {
        pickers::filter_box(view, &filter, 400.0);
        let (f, f2, rows) = (filter.clone(), filter.clone(), rows.clone());
        let (c, c2, d) = (configs.clone(), configs.clone(), default.clone());
        view.add(crate::gui::widget::dynamic(
            move || format!("{}\n{}", f.borrow(), c2.get().0.0.len()),
            move || {
                let changed = c.get().0;
                let mut shown = pickers::sort(rows.iter(), &f2.borrow());
                shown.sort_by_key(|r| !changed.contains(&r.id));
                let mut table = Table::default();
                for r in shown {
                    let id = r.id.clone();
                    table.add(pickers::item_with_label(&r.icon, &r.label)).expand_cell_x();
                    table.add(controls::label(if changed.contains(&id) { "*" } else { " " }));
                    let (i, c3, d3) = (id.clone(), c.clone(), d.clone());
                    table.add(controls::icon_button("edit", "", move |cx: &mut Cx, _| {
                        let page = block_page(i.clone(), c3.clone(), d3.clone());
                        cx.later(move |host| crate::gui::open(host, page));
                    }));
                    let c4 = c.clone();
                    table.add(controls::icon_button("reset", "Reset", move |_, _| {
                        let mut all = c4.get();
                        all.0.0.retain(|(k, _)| k != &id);
                        c4.set(all);
                    }));
                    table.row();
                }
                Box::new(table) as Box<dyn Widget>
            },
        ))
        .expand_x();
    })
}
