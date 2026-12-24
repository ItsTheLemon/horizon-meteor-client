//! `systems.modules.render.BlockSelection`. Shapes are the block state's own outline (no random
//! offset).
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, ShapeMode, rgba};
use crate::settings::{Setting, Settings, boolean, color};
use mod_api::{ClientHost, CrosshairTarget};

struct BlockSelection {
    advanced: Setting<bool>,
    one_side: Setting<bool>,
    mode: Setting<ShapeMode>,
    side: Setting<Color>,
    line: Setting<Color>,
    hide_inside: Setting<bool>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "block-selection", "Modifies how your block selection is rendered."),
        BlockSelection::new,
    );
}

impl BlockSelection {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        BlockSelection {
            advanced: g.add(boolean("advanced", "Shows a more advanced outline on different types of shape blocks.", true)),
            one_side: g.add(boolean("single-side", "Only renders the side you are looking at.", false)),
            mode: g.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both)),
            side: g.add(color("side-color", "The side color.", rgba(255, 255, 255, 50))),
            line: g.add(color("line-color", "The line color.", rgba(255, 255, 255, 255))),
            hide_inside: g.add(boolean("hide-when-inside-block", "Hide selection when inside target block.", true)),
        }
    }
}

/// `VoxelShape.forAllEdges`: the edges of the union of `boxes`.
fn edges(boxes: &[[f64; 6]], mut edge: impl FnMut([f64; 3], [f64; 3])) {
    let coords = |axis: usize| {
        let mut v: Vec<f64> = boxes.iter().flat_map(|b| [b[axis], b[axis + 3]]).collect();
        v.sort_by(f64::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
        v
    };
    let c = [coords(0), coords(1), coords(2)];
    let filled = |i: [isize; 3]| {
        if (0..3).any(|a| i[a] < 0 || i[a] as usize + 1 >= c[a].len()) {
            return false;
        }
        let mid: [f64; 3] = std::array::from_fn(|a| (c[a][i[a] as usize] + c[a][i[a] as usize + 1]) / 2.0);
        boxes.iter().any(|b| (0..3).all(|a| mid[a] > b[a] && mid[a] < b[a + 3]))
    };
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        for iu in 0..c[u].len() {
            for iv in 0..c[v].len() {
                let mut start = None;
                for k in 0..c[axis].len() {
                    let on = k + 1 < c[axis].len() && {
                        let cell = |du: isize, dv: isize| {
                            let mut i = [0isize; 3];
                            i[axis] = k as isize;
                            i[u] = iu as isize + du;
                            i[v] = iv as isize + dv;
                            filled(i)
                        };
                        let (a, b, d, e) = (cell(-1, -1), cell(0, -1), cell(-1, 0), cell(0, 0));
                        let count = [a, b, d, e].iter().filter(|x| **x).count();
                        count % 2 == 1 || (count == 2 && a == e)
                    };
                    match (on, start) {
                        (true, None) => start = Some(k),
                        (false, Some(s)) => {
                            let mut p = [0.0; 3];
                            p[axis] = c[axis][s];
                            p[u] = c[u][iu];
                            p[v] = c[v][iv];
                            let mut q = p;
                            q[axis] = c[axis][k];
                            edge(p, q);
                            start = None;
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

impl Behaviour for BlockSelection {
    fn hides_block_outline(&self) -> bool {
        true
    }

    fn render_3d(&mut self, _: &Module, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let Some(CrosshairTarget::Block { pos, state, hit, .. }) = host.crosshair_target() else { return };
        if self.hide_inside.get() && hit.inside {
            return;
        }
        let Some(boxes) = host.state_outline(state).filter(|b| !b.is_empty()) else { return };
        let p = [f64::from(pos.x), f64::from(pos.y), f64::from(pos.z)];
        let at = |v: [f64; 3]| [p[0] + v[0], p[1] + v[1], p[2] + v[2]];
        let min: [f64; 3] = std::array::from_fn(|a| boxes.iter().map(|b| b[a]).fold(f64::INFINITY, f64::min));
        let max: [f64; 3] = std::array::from_fn(|a| boxes.iter().map(|b| b[a + 3]).fold(f64::NEG_INFINITY, f64::max));
        let (side_color, line_color, mode) = (self.side.get(), self.line.get(), self.mode.get());
        let mut r = Renderer3D::default();
        if self.one_side.get() {
            // the hit face of the bounds, as a flat box
            let (mut a, mut b) = (at(min), at(max));
            let axis = (0..3).find(|&a| hit.face[a] != 0).unwrap_or(1);
            let far = hit.face[axis] > 0;
            let at_face = if far { b[axis] } else { a[axis] };
            a[axis] = at_face;
            b[axis] = at_face;
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let mut c1 = a;
            c1[u] = b[u];
            let mut c2 = a;
            c2[v] = b[v];
            if mode.lines() {
                for (from, to) in [(a, c1), (c1, b), (b, c2), (c2, a)] {
                    r.line(from, to, line_color);
                }
            }
            if mode.sides() {
                r.quad([a, c1, b, c2], side_color);
            }
        } else if self.advanced.get() {
            if mode.lines() {
                edges(&boxes, |a, b| r.line(at(a), at(b), line_color));
            }
            if mode.sides() {
                for b in &boxes {
                    r.box_sides(at([b[0], b[1], b[2]]), at([b[3], b[4], b[5]]), side_color, 0);
                }
            }
        } else {
            r.boxed(at(min), at(max), side_color, line_color, mode, 0);
        }
        r.flush(&mut *event.draw);
    }
}
