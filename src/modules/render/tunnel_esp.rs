//! `systems.modules.render.TunnelESP`. Java searches 48 chunks a tick on a worker; here a chunk's
//! sections are read and searched on the tick, two chunks at a time.
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, ShapeMode, dir, rgba};
use crate::settings::{Setting, Settings, boolean, color, double};
use mod_api::{ChunkRef, ClientHost, Heightmap, HostBlockStates, SectionData};
use std::collections::{HashMap, HashSet};

const PER_TICK: usize = 2;

struct TunnelEsp {
    height: Setting<f64>,
    connected: Setting<bool>,
    mode: Setting<ShapeMode>,
    side: Setting<Color>,
    line: Setting<Color>,
    chunks: HashMap<(i32, i32), HashSet<[i32; 3]>>,
    /// Palette text to (air, holds fluid, empty collision).
    facts: HashMap<String, Facts>,
}

#[derive(Clone, Copy)]
struct Facts {
    air: bool,
    fluid: bool,
    empty: bool,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Render, "tunnel-esp", "Highlights tunnels."), |s: &Settings| {
        let g = s.default_group();
        TunnelEsp {
            height: g.add(double("height", "Height of the rendered box.", 0.1).slider_max(2)),
            connected: g.add(boolean("connected", "If neighbouring holes should be connected.", true)),
            mode: g.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both)),
            side: g.add(color("side-color", "The side color.", rgba(255, 175, 25, 50))),
            line: g.add(color("line-color", "The line color.", rgba(255, 175, 25, 255))),
            chunks: HashMap::new(),
            facts: HashMap::new(),
        }
    });
}

fn facts(host: &dyn ClientHost, text: &str) -> Facts {
    let name = text.split('[').next().unwrap_or(text);
    let air = matches!(name, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air");
    let fluid = matches!(name, "minecraft:water" | "minecraft:lava" | "minecraft:bubble_column") || text.contains("waterlogged=true");
    let empty = air || host.block_state_id(name).is_none_or(|s| crate::interact::collision_boxes(host, s).is_empty());
    Facts { air, fluid, empty }
}

/// The chunk and its four neighbours' sections, indexed by section y.
struct Around {
    sections: HashMap<(i32, i32, i32), (Vec<Facts>, Vec<u16>)>,
}

impl Around {
    const VOID: Facts = Facts { air: true, fluid: false, empty: true };

    fn get(&self, x: i32, y: i32, z: i32) -> Facts {
        self.sections
            .get(&(x >> 4, y >> 4, z >> 4))
            .and_then(|(palette, blocks)| {
                let i = (((y & 15) << 8) | ((z & 15) << 4) | (x & 15)) as usize;
                palette.get(usize::from(*blocks.get(i)?)).copied()
            })
            .unwrap_or(Self::VOID)
    }

    fn walk_on(&self, x: i32, y: i32, z: i32) -> bool {
        let f = self.get(x, y, z);
        !f.air && !f.fluid && !f.empty
    }

    fn walk_through(&self, x: i32, y: i32, z: i32) -> bool {
        let f = self.get(x, y, z);
        f.air || (!f.fluid && f.empty)
    }

    fn walk_in(&self, x: i32, y: i32, z: i32) -> bool {
        self.walk_on(x, y - 1, z)
            && self.walk_through(x, y, z)
            && !self.walk_through(x, y + 2, z)
            && self.walk_through(x, y + 1, z)
    }

    /// 0 walkable, 1 partly blocked, 2 fully blocked.
    fn side(&self, x: i32, y: i32, z: i32) -> u8 {
        if self.walk_in(x, y, z) {
            0
        } else if !self.walk_through(x, y, z) && !self.walk_through(x, y + 1, z) {
            2
        } else {
            1
        }
    }

    fn tunnel(&self, x: i32, y: i32, z: i32) -> bool {
        if !self.walk_in(x, y, z) {
            return false;
        }
        let s = [self.side(x + 1, y, z), self.side(x - 1, y, z), self.side(x, y, z + 1), self.side(x, y, z - 1)];
        s == [0, 0, 2, 2] || s == [2, 2, 0, 0]
    }
}

impl TunnelEsp {
    fn search(&mut self, host: &dyn ClientHost, chunk: ChunkRef, loaded: &HashMap<(i32, i32), ChunkRef>) -> HashSet<[i32; 3]> {
        let [cx, cz] = chunk.pos();
        let mut around = Around { sections: HashMap::new() };
        for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
            let Some(c) = loaded.get(&(cx + dx, cz + dz)) else { continue };
            for s in c.sections(host).unwrap_or_default() {
                let SectionData { y, block_palette, blocks, .. } = s;
                let palette = block_palette
                    .iter()
                    .map(|t| *self.facts.entry(t.clone()).or_insert_with(|| facts(host, t)))
                    .collect();
                around.sections.insert((cx + dx, y, cz + dz), (palette, blocks));
            }
        }
        let mut set = HashSet::new();
        let Some(heights) = chunk.heightmap(host, Heightmap::WorldSurface) else { return set };
        let min_y = host.client_session().client_level().and_then(|l| l.height(host)).map_or(-64, |h| h.0);
        for x in 0..16 {
            for z in 0..16 {
                let height = i32::from(heights[(x + z * 16) as usize]);
                for y in min_y..height {
                    if around.tunnel(cx * 16 + x, y, cz * 16 + z) {
                        set.insert([x, y, z]);
                    }
                }
            }
        }
        // lone holes inside the chunk are dropped
        set.iter()
            .copied()
            .filter(|&[x, y, z]| {
                x == 0 || x == 15 || z == 0 || z == 15
                    || [[1, 0], [0, -1], [0, 1], [-1, 0]].iter().any(|d| set.contains(&[x + d[0], y, z + d[1]]))
            })
            .collect()
    }
}

impl Behaviour for TunnelEsp {
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.chunks.clear();
    }

    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let _ = host.block_states();
        let Some(level) = host.client_session().client_level() else { return };
        let loaded: HashMap<(i32, i32), ChunkRef> =
            level.loaded_chunks(host).unwrap_or_default().into_iter().map(|c| (c.pos().into(), c)).collect();
        self.chunks.retain(|k, _| loaded.contains_key(k));
        let Some(p) = crate::utils::me(host).and_then(|e| e.position(host)) else { return };
        let (px, pz) = ((p[0].floor() as i32) >> 4, (p[2].floor() as i32) >> 4);
        // nearest first
        let mut wanted: Vec<_> = loaded.iter().filter(|(k, _)| !self.chunks.contains_key(k)).map(|(k, c)| (*k, *c)).collect();
        wanted.sort_by_key(|((x, z), _)| (x - px).abs().max((z - pz).abs()));
        for (key, chunk) in wanted.into_iter().take(PER_TICK) {
            let found = self.search(host, chunk, &loaded);
            self.chunks.insert(key, found);
        }
    }

    fn render_3d(&mut self, _: &Module, _: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let mut r = Renderer3D::default();
        for (&(cx, cz), positions) in &self.chunks {
            for &[x, y, z] in positions {
                let mut exclude = 0;
                if self.connected.get() {
                    for ([dx, dz], bit) in [([1, 0], dir::EAST), ([0, -1], dir::NORTH), ([0, 1], dir::SOUTH), ([-1, 0], dir::WEST)] {
                        let (nx, nz) = (x + dx, z + dz);
                        let key = (cx + (nx >> 4), cz + (nz >> 4));
                        if self.chunks.get(&key).is_some_and(|c| c.contains(&[nx & 15, y, nz & 15])) {
                            exclude |= bit;
                        }
                    }
                }
                let (x, y, z) = (f64::from(cx * 16 + x), f64::from(y), f64::from(cz * 16 + z));
                r.boxed([x, y, z], [x + 1.0, y + self.height.get(), z + 1.0], self.side.get(), self.line.get(), self.mode.get(), exclude);
            }
        }
        r.flush(&mut *event.draw);
    }
}
