//! `systems.modules.render.HoleESP`. The top to bottom fade of the sides is drawn in bands.
use crate::interact::collision_boxes;
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, ShapeMode, dir, rgba};
use crate::settings::{Setting, Settings, boolean, color, double, int};
use mod_api::{BlockState, ClientHost, HostBlockStates};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Bedrock,
    Obsidian,
    Mixed,
}

struct HoleEsp {
    horizontal: Setting<i32>,
    vertical: Setting<i32>,
    hole_height: Setting<i32>,
    doubles: Setting<bool>,
    ignore_own: Setting<bool>,
    webs: Setting<bool>,
    mode: Setting<ShapeMode>,
    height: Setting<f64>,
    top_quad: Setting<bool>,
    bottom_quad: Setting<bool>,
    colors: [(Setting<Color>, Setting<Color>); 3],
    holes: Vec<([i32; 3], Kind, i32)>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "hole-esp", "Displays holes that you will take less damage in."),
        HoleEsp::new,
    );
}

impl HoleEsp {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let r = settings.group("Render");
        let horizontal = g.add(int("horizontal-radius", "Horizontal radius in which to search for holes.", 10).min(0).slider_max(32));
        let vertical = g.add(int("vertical-radius", "Vertical radius in which to search for holes.", 5).min(0).slider_max(32));
        let hole_height = g.add(int("min-height", "Minimum hole height required to be rendered.", 3).min(1).slider_min(1));
        let doubles = g.add(boolean("doubles", "Highlights double holes that can be stood across.", true));
        let ignore_own = g.add(boolean("ignore-own", "Ignores rendering the hole you are currently standing in.", false));
        let webs = g.add(boolean("webs", "Whether to show holes that have webs inside of them.", false));
        let mode = r.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both));
        let height = r.add(double("height", "The height of rendering.", 0.2).min(0));
        let top_quad = r.add(boolean("top-quad", "Whether to render a quad at the top of the hole.", true));
        let bottom_quad = r.add(boolean("bottom-quad", "Whether to render a quad at the bottom of the hole.", false));
        let c = |name, desc, v: [i32; 4]| r.add(color(name, desc, rgba(v[0], v[1], v[2], v[3])));
        let colors = [
            (
                c("bedrock-top", "The top color for holes that are completely bedrock.", [100, 255, 0, 200]),
                c("bedrock-bottom", "The bottom color for holes that are completely bedrock.", [100, 255, 0, 0]),
            ),
            (
                c("obsidian-top", "The top color for holes that are completely obsidian.", [255, 0, 0, 200]),
                c("obsidian-bottom", "The bottom color for holes that are completely obsidian.", [255, 0, 0, 0]),
            ),
            (
                c("mixed-top", "The top color for holes that have mixed bedrock and obsidian.", [255, 127, 0, 200]),
                c("mixed-bottom", "The bottom color for holes that have mixed bedrock and obsidian.", [255, 127, 0, 0]),
            ),
        ];
        HoleEsp {
            horizontal, vertical, hole_height, doubles, ignore_own, webs, mode, height, top_quad, bottom_quad, colors,
            holes: Vec::new(),
        }
    }

    fn render_hole(&self, r: &mut Renderer3D, pos: [i32; 3], kind: Kind, exclude: i32) {
        let [x, y, z] = pos.map(f64::from);
        let (top, bottom) = &self.colors[kind as usize];
        let (mut top, mut bottom) = (top.get(), bottom.get());
        let h = self.height.get();
        let shown = |d: i32| exclude & d == 0;
        let mode = self.mode.get();
        if mode.lines() {
            for (a, b, p, q) in [
                (dir::WEST, dir::NORTH, x, z),
                (dir::WEST, dir::SOUTH, x, z + 1.0),
                (dir::EAST, dir::NORTH, x + 1.0, z),
                (dir::EAST, dir::SOUTH, x + 1.0, z + 1.0),
            ] {
                if shown(a) && shown(b) {
                    r.gradient_line([p, y, q], [p, y + h, q], bottom, top);
                }
            }
            for (d, a, b) in [
                (dir::NORTH, [x, z], [x + 1.0, z]),
                (dir::SOUTH, [x, z + 1.0], [x + 1.0, z + 1.0]),
                (dir::WEST, [x, z], [x, z + 1.0]),
                (dir::EAST, [x + 1.0, z], [x + 1.0, z + 1.0]),
            ] {
                if shown(d) {
                    r.line([a[0], y, a[1]], [b[0], y, b[1]], bottom);
                    r.line([a[0], y + h, a[1]], [b[0], y + h, b[1]], top);
                }
            }
        }
        if mode.sides() {
            top.a /= 2;
            bottom.a /= 2;
            if shown(dir::UP) && self.top_quad.get() {
                r.quad_horizontal(x, y + h, z, x + 1.0, z + 1.0, top);
            }
            if shown(dir::DOWN) && self.bottom_quad.get() {
                r.quad_horizontal(x, y, z, x + 1.0, z + 1.0, bottom);
            }
            const BANDS: i32 = 8;
            let mix = |t: f64| {
                let m = |a: i32, b: i32| (f64::from(a) + f64::from(b - a) * t).round() as i32;
                rgba(m(bottom.r, top.r), m(bottom.g, top.g), m(bottom.b, top.b), m(bottom.a, top.a))
            };
            for (d, a, b) in [
                (dir::NORTH, [x, z], [x + 1.0, z]),
                (dir::SOUTH, [x, z + 1.0], [x + 1.0, z + 1.0]),
                (dir::WEST, [x, z], [x, z + 1.0]),
                (dir::EAST, [x + 1.0, z], [x + 1.0, z + 1.0]),
            ] {
                if shown(d) {
                    for i in 0..BANDS {
                        let (lo, hi) = (f64::from(i) / f64::from(BANDS), f64::from(i + 1) / f64::from(BANDS));
                        let c = mix((lo + hi) / 2.0);
                        r.quad([[a[0], y + h * lo, a[1]], [b[0], y + h * lo, b[1]], [b[0], y + h * hi, b[1]], [a[0], y + h * hi, a[1]]], c);
                    }
                }
            }
        }
    }
}

impl Behaviour for HoleEsp {
    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        self.holes.clear();
        let Some(level) = host.client_session().client_level() else { return };
        let states = host.block_states();
        let Some(own) = crate::utils::me(host).and_then(|e| e.position(host)).map(|p| p.map(|c| c.floor() as i32)) else {
            return;
        };
        let solid = |state: BlockState| !collision_boxes(host, state).is_empty();
        let at = |p: [i32; 3]| level.block_state(host, p);
        let id = |p: [i32; 3]| level.block(host, p).map(|b| b.id(host));
        let (webs, height, ignore_own) = (self.webs.get(), self.hole_height.get(), self.ignore_own.get());
        let valid = |p: [i32; 3]| {
            if ignore_own && own == p {
                return false;
            }
            let Some(state) = at(p) else { return false };
            if solid(state) || (!webs && id(p).as_deref() == Some("minecraft:cobweb")) {
                return false;
            }
            (0..height).all(|i| !at([p[0], p[1] + i, p[2]]).is_some_and(solid))
        };
        // 1 bedrock-like, 2 obsidian-like, 0 neither
        let wall = |p: [i32; 3]| {
            let Some(state) = at(p) else { return 0 };
            let breakable = states.destroy_speed(state).is_some_and(|s| s >= 0.0);
            if !breakable && solid(state) {
                1
            } else if breakable && states.explosion_resistance(state).is_some_and(|r| r >= 600.0) {
                2
            } else {
                0
            }
        };
        const SIDES: [([i32; 3], i32); 5] = [
            ([0, -1, 0], dir::DOWN),
            ([0, 0, -1], dir::NORTH),
            ([0, 0, 1], dir::SOUTH),
            ([-1, 0, 0], dir::WEST),
            ([1, 0, 0], dir::EAST),
        ];
        let add = |p: [i32; 3], d: [i32; 3]| [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
        let doubles = self.doubles.get();
        let mut holes = Vec::new();
        // `block_iterator` borrows the host like the closures above
        crate::utils::block_iterator(host, self.horizontal.get(), self.vertical.get(), |pos, _| {
            if !valid(pos) {
                return;
            }
            let (mut bedrock, mut obsidian, mut air) = (0, 0, None);
            for (step, bit) in SIDES {
                let beside = add(pos, step);
                match wall(beside) {
                    1 => bedrock += 1,
                    2 => obsidian += 1,
                    _ if bit == dir::DOWN => return,
                    _ if doubles && air.is_none() && valid(beside) => {
                        for (second, _) in SIDES {
                            if second == [-step[0], -step[1], -step[2]] {
                                continue;
                            }
                            match wall(add(beside, second)) {
                                1 => bedrock += 1,
                                2 => obsidian += 1,
                                _ => return,
                            }
                        }
                        air = Some(bit);
                    }
                    _ => {}
                }
            }
            let kind = |all: i32| {
                if obsidian == all {
                    Kind::Obsidian
                } else if bedrock == all {
                    Kind::Bedrock
                } else {
                    Kind::Mixed
                }
            };
            match air {
                None if obsidian + bedrock == 5 => holes.push((pos, kind(5), 0)),
                Some(bit) if doubles && obsidian + bedrock == 8 => holes.push((pos, kind(8), bit)),
                _ => {}
            }
        });
        self.holes = holes;
    }

    fn render_3d(&mut self, _: &Module, _: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let mut r = Renderer3D::default();
        for &(pos, kind, exclude) in &self.holes {
            self.render_hole(&mut r, pos, kind, exclude);
        }
        r.flush(&mut *event.draw);
    }
}
