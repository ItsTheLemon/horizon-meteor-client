//! `renderer.Renderer3D` and `ShapeMode`: lines and quads in the world, drawn through walls as
//! Meteor's pipelines (no depth test). Shared by every module; `flush` at the end of `render_3d`.
use crate::settings::SettingColor;
use mod_api::{WorldDepth, WorldDrawContext, WorldLine, WorldQuad};

crate::meteor_enum!(
    pub enum ShapeMode { Lines => "Lines", Sides => "Sides", Both => "Both" }
);
impl ShapeMode {
    pub fn lines(self) -> bool {
        self != ShapeMode::Sides
    }
    pub fn sides(self) -> bool {
        self != ShapeMode::Lines
    }
}

/// `utils.world.Dir`: the faces left out of a box.
pub mod dir {
    pub const UP: i32 = 1 << 1;
    pub const DOWN: i32 = 1 << 2;
    pub const NORTH: i32 = 1 << 3;
    pub const SOUTH: i32 = 1 << 4;
    pub const WEST: i32 = 1 << 5;
    pub const EAST: i32 = 1 << 6;
}

pub type Color = SettingColor;

pub fn argb(c: Color) -> u32 {
    ((c.a.clamp(0, 255) as u32) << 24) | ((c.r.clamp(0, 255) as u32) << 16) | ((c.g.clamp(0, 255) as u32) << 8) | c.b.clamp(0, 255) as u32
}
pub fn rgba(r: i32, g: i32, b: i32, a: i32) -> Color {
    Color { r, g, b, a, rainbow: false }
}
pub fn with_alpha(mut c: Color, a: i32) -> Color {
    c.a = a.clamp(0, 255);
    c
}
fn mix(a: Color, b: Color, t: f64) -> Color {
    let m = |x: i32, y: i32| (x as f64 + (y - x) as f64 * t).round() as i32;
    rgba(m(a.r, b.r), m(a.g, b.g), m(a.b, b.b), m(a.a, b.a))
}

/// The same colour for the 2D renderer.
pub fn col(c: Color) -> crate::gui::theme::Col {
    crate::gui::theme::Col::new(c.r, c.g, c.b).with_alpha(c.a)
}

#[derive(Default)]
pub struct Renderer3D {
    lines: Vec<WorldLine>,
    quads: Vec<WorldQuad>,
}

type P = [f64; 3];

impl Renderer3D {
    pub fn line(&mut self, from: P, to: P, c: Color) {
        if c.a > 0 {
            self.lines.push(WorldLine::new(from, to, argb(c), 1.0, WorldDepth::ThroughWalls));
        }
    }
    /// A line with a colour at each end (drawn in eight steps: a world line has one colour).
    pub fn gradient_line(&mut self, from: P, to: P, a: Color, b: Color) {
        if argb(a) == argb(b) {
            return self.line(from, to, a);
        }
        let at = |t: f64| [0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * t);
        for i in 0..8 {
            self.line(at(i as f64 / 8.0), at((i + 1) as f64 / 8.0), mix(a, b, (i as f64 + 0.5) / 8.0));
        }
    }
    /// Corners in order round the quad.
    pub fn quad(&mut self, corners: [P; 4], c: Color) {
        if c.a > 0 {
            self.quads.push(WorldQuad::new(corners, argb(c), WorldDepth::ThroughWalls));
        }
    }
    /// A quad in the x/z plane at `y`.
    pub fn quad_horizontal(&mut self, x1: f64, y: f64, z1: f64, x2: f64, z2: f64, c: Color) {
        self.quad([[x1, y, z1], [x1, y, z2], [x2, y, z2], [x2, y, z1]], c);
    }
    /// An upright quad from one bottom corner to the opposite top one.
    pub fn quad_vertical(&mut self, a: P, b: P, c: Color) {
        self.quad([a, [a[0], b[1], a[2]], b, [b[0], a[1], b[2]]], c);
    }
    /// `gradientQuadVertical`: `a_color` at `a`'s height to `b_color` at `b`'s (drawn in sixteen bands: a
    /// world quad has one colour).
    pub fn gradient_quad_vertical(&mut self, a: P, b: P, a_color: Color, b_color: Color) {
        let y = |t: i32| a[1] + (b[1] - a[1]) * f64::from(t) / 16.0;
        for i in 0..16 {
            let c = mix(a_color, b_color, (f64::from(i) + 0.5) / 16.0);
            self.quad_vertical([a[0], y(i), a[2]], [b[0], y(i + 1), b[2]], c);
        }
    }
    /// A four-sided face: its outline, its fill or both.
    pub fn side(&mut self, p: [P; 4], side: Color, line: Color, mode: ShapeMode) {
        if mode.lines() {
            for i in 0..4 {
                self.line(p[i], p[(i + 1) % 4], line);
            }
        }
        if mode.sides() {
            self.quad(p, side);
        }
    }
    pub fn box_lines(&mut self, a: P, b: P, c: Color, exclude: i32) {
        use dir::*;
        let v = |x: usize, y: usize, z: usize| [[a, b][x][0], [a, b][y][1], [a, b][z][2]];
        let open = |d1: i32, d2: i32| exclude & d1 == 0 && exclude & d2 == 0;
        for (x, xd) in [(0, WEST), (1, EAST)] {
            for (z, zd) in [(0, NORTH), (1, SOUTH)] {
                if open(xd, zd) {
                    self.line(v(x, 0, z), v(x, 1, z), c);
                }
            }
        }
        for (y, yd) in [(0, DOWN), (1, UP)] {
            for (x, xd) in [(0, WEST), (1, EAST)] {
                if open(xd, yd) {
                    self.line(v(x, y, 0), v(x, y, 1), c);
                }
            }
            for (z, zd) in [(0, NORTH), (1, SOUTH)] {
                if open(zd, yd) {
                    self.line(v(0, y, z), v(1, y, z), c);
                }
            }
        }
    }
    pub fn box_sides(&mut self, a: P, b: P, c: Color, exclude: i32) {
        use dir::*;
        let v = |x: usize, y: usize, z: usize| [[a, b][x][0], [a, b][y][1], [a, b][z][2]];
        if exclude & WEST == 0 {
            self.quad([v(0, 0, 0), v(0, 0, 1), v(0, 1, 1), v(0, 1, 0)], c);
        }
        if exclude & EAST == 0 {
            self.quad([v(1, 0, 0), v(1, 1, 0), v(1, 1, 1), v(1, 0, 1)], c);
        }
        if exclude & NORTH == 0 {
            self.quad([v(0, 0, 0), v(0, 1, 0), v(1, 1, 0), v(1, 0, 0)], c);
        }
        if exclude & SOUTH == 0 {
            self.quad([v(0, 0, 1), v(1, 0, 1), v(1, 1, 1), v(0, 1, 1)], c);
        }
        if exclude & DOWN == 0 {
            self.quad([v(0, 0, 0), v(1, 0, 0), v(1, 0, 1), v(0, 0, 1)], c);
        }
        if exclude & UP == 0 {
            self.quad([v(0, 1, 0), v(0, 1, 1), v(1, 1, 1), v(1, 1, 0)], c);
        }
    }
    pub fn boxed(&mut self, a: P, b: P, side: Color, line: Color, mode: ShapeMode, exclude: i32) {
        if mode.lines() {
            self.box_lines(a, b, line, exclude);
        }
        if mode.sides() {
            self.box_sides(a, b, side, exclude);
        }
    }
    pub fn block(&mut self, p: [i32; 3], side: Color, line: Color, mode: ShapeMode, exclude: i32) {
        let a = [p[0] as f64, p[1] as f64, p[2] as f64];
        self.boxed(a, [a[0] + 1.0, a[1] + 1.0, a[2] + 1.0], side, line, mode, exclude);
    }

    /// `depthRenderer`: the same, hidden behind blocks.
    pub fn flush_tested(mut self, draw: &mut dyn WorldDrawContext) {
        for l in &mut self.lines {
            l.depth = WorldDepth::Tested;
        }
        for q in &mut self.quads {
            q.depth = WorldDepth::Tested;
        }
        self.flush(draw);
    }

    pub fn flush(self, draw: &mut dyn WorldDrawContext) {
        // each call is all or nothing against the view's budget, so send it in pieces
        for chunk in self.quads.chunks(512) {
            let _ = draw.quads(chunk);
        }
        for chunk in self.lines.chunks(512) {
            let _ = draw.lines(chunk);
        }
    }
}

/// `RenderUtils.renderTickingBlock`: boxes that fade over `duration` ticks.
struct Ticking {
    pos: [i32; 3],
    side: Color,
    line: Color,
    mode: ShapeMode,
    ticks: i32,
    duration: i32,
}

thread_local! {
    static TICKING: std::cell::RefCell<Vec<Ticking>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn render_ticking_block(pos: [i32; 3], side: Color, line: Color, mode: ShapeMode, duration: i32) {
    TICKING.with_borrow_mut(|t| {
        t.retain(|b| b.pos != pos);
        t.push(Ticking { pos, side, line, mode, ticks: duration, duration });
    });
}

pub fn tick_blocks() {
    TICKING.with_borrow_mut(|t| {
        t.retain_mut(|b| {
            b.ticks -= 1;
            b.ticks > 0
        });
    });
}

/// The fading boxes (`fade`, no `shrink`).
pub fn ticking_blocks(r: &mut Renderer3D, partial: f32) {
    TICKING.with_borrow(|t| {
        for b in t {
            let d = (b.ticks as f32 - partial).max(0.0) / b.duration as f32;
            let faded = |c: Color| {
                let mut c = c;
                c.a = (c.a as f32 * d) as i32;
                c
            };
            r.block(b.pos, faded(b.side), faded(b.line), b.mode, 0);
        }
    });
}
