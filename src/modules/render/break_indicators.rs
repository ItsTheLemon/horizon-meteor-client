//! `systems.modules.render.BreakIndicators`. The progress is read once a tick. The blocks of
//! HighwayBuilder and PacketMine are drawn from [`set_packet_blocks`].
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, ShapeMode, rgba};
use crate::settings::{Setting, Settings, boolean, color};
use mod_api::ClientHost;

thread_local! {
    static PACKET: std::cell::RefCell<Vec<([i32; 3], f64)>> = Default::default();
    static HIGHWAY: std::cell::RefCell<Vec<([i32; 3], f64)>> = Default::default();
}

/// HighwayBuilder's two double-mined blocks, with their progress.
pub fn set_highway_blocks(blocks: Vec<([i32; 3], f64)>) {
    HIGHWAY.set(blocks);
}

/// The blocks PacketMine is mining, with their progress.
pub fn set_packet_blocks(blocks: Vec<([i32; 3], f64)>) {
    PACKET.set(blocks);
}

struct BreakIndicators {
    mode: Setting<ShapeMode>,
    packet_mine: Setting<bool>,
    start_side: Setting<Color>,
    start_line: Setting<Color>,
    end_side: Setting<Color>,
    end_line: Setting<Color>,
    state: crate::interact::BreakState,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "break-indicators", "Renders the progress of a block being broken."),
        BreakIndicators::new,
    );
}

impl BreakIndicators {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let mode = g.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both));
        let packet_mine = g.add(boolean("packet-mine", "Whether or not to render blocks being packet mined.", true));
        let m = mode.clone();
        let start_side = g.add(
            color("start-side-color", "The side color for the non-broken block.", rgba(25, 252, 25, 150)).visible(move || m.get().sides()),
        );
        let m = mode.clone();
        let start_line = g.add(
            color("start-line-color", "The line color for the non-broken block.", rgba(25, 252, 25, 150)).visible(move || m.get().lines()),
        );
        let m = mode.clone();
        let end_side = g.add(
            color("end-side-color", "The side color for the fully-broken block.", rgba(255, 25, 25, 150)).visible(move || m.get().sides()),
        );
        let m = mode.clone();
        let end_line = g.add(
            color("end-line-color", "The line color for the fully-broken block.", rgba(255, 25, 25, 150)).visible(move || m.get().lines()),
        );
        BreakIndicators { mode, packet_mine, start_side, start_line, end_side, end_line, state: Default::default() }
    }

    fn render_block(&self, r: &mut Renderer3D, host: &dyn ClientHost, pos: [i32; 3], shrink: f64, progress: f64) {
        let Some(state) = host.client_session().client_level().and_then(|l| l.block_state(host, pos)) else { return };
        let boxes = host.state_outline(state).unwrap_or_default();
        // (min, max) over the outline's boxes
        let Some(bounds) = boxes.iter().copied().reduce(|a, b| {
            [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2]), a[3].max(b[3]), a[4].max(b[4]), a[5].max(b[5])]
        }) else {
            return;
        };
        // contracted by `shrink` of its size and centred again
        let corner = |side: usize| {
            [0, 1, 2].map(|i| {
                let (lo, hi) = (f64::from(bounds[i]), f64::from(bounds[i + 3]));
                let size = hi - lo;
                let at = if side == 0 { lo + size * shrink / 2.0 } else { hi - size * shrink / 2.0 };
                f64::from(pos[i]) + at
            })
        };
        let mix = |a: Color, b: Color| {
            let m = |x: i32, y: i32| (f64::from(x) + f64::from(y - x) * progress).round() as i32;
            rgba(m(a.r, b.r), m(a.g, b.g), m(a.b, b.b), m(a.a, b.a))
        };
        let half = |mut c: Color| {
            c.a /= 2;
            c
        };
        let sides = mix(half(self.start_side.get()), half(self.end_side.get()));
        let lines = mix(self.start_line.get(), self.end_line.get());
        r.boxed(corner(0), corner(1), sides, lines, self.mode.get(), 0);
    }
}

impl Behaviour for BreakIndicators {
    fn tick_post(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.state = crate::interact::break_state();
    }

    fn render_3d(&mut self, _: &Module, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let mut r = Renderer3D::default();
        let own = self.state.own;
        if let Some((pos, stage)) = own {
            let stage = f64::from(stage);
            self.render_block(&mut r, host, pos, 1.0 - stage, stage);
        }
        for &(pos, stage) in &self.state.cracks {
            if own.is_some_and(|o| o.0 == pos) {
                continue;
            }
            let shrink = (9.0 - (f64::from(stage) + 1.0)) / 9.0;
            self.render_block(&mut r, host, pos, shrink, 1.0 - shrink);
        }
        HIGHWAY.with_borrow(|blocks| {
            for &(pos, progress) in blocks {
                let p = progress.min(1.0);
                self.render_block(&mut r, host, pos, 1.0 - p, p);
            }
        });
        if self.packet_mine.get() {
            PACKET.with_borrow(|blocks| {
                for &(pos, progress) in blocks {
                    if progress.is_finite() {
                        let p = progress.min(1.0);
                        self.render_block(&mut r, host, pos, 1.0 - p, p);
                    }
                }
            });
        }
        r.flush(&mut *event.draw);
    }
}
