//! `systems.modules.movement.SafeWalk`.
use crate::keys;
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{Me, me};
use crate::renderer::{Renderer3D, ShapeMode, rgba};
use crate::settings::{Setting, Settings, boolean, double, int};
use mod_api::ClientHost;
use mod_api::{ClipBlock, ClipFluid};

#[derive(Clone)]
struct Set {
    fall_distance: Setting<i32>,
    sneak: Setting<bool>,
    safe_sneak: Setting<bool>,
    sneak_sprint: Setting<bool>,
    edge_distance: Setting<f64>,
    render_edge_distance: Setting<bool>,
    render_player_box: Setting<bool>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let sg_render = settings.group("Render");
        let fall_distance = sg_general.add(int("minimum-fall-distance", "The minimum number of blocks you are expected to fall before the module activates.", 1).min(1));
        let sneak = sg_general.add(boolean("sneak", "Sneak when approaching edge of block.", false));
        let safe_sneak = sg_general.add(boolean("safe-sneak", "Prevent you from falling if sneak doesn't trigger correctly.", true).visible({ let sneak = sneak.clone(); move || sneak.get() }));
        let sneak_sprint = sg_general.add(boolean("sneak-on-sprint", "Sneak even when sprinting at the block edge.", true).visible({ let sneak = sneak.clone(); move || sneak.get() }));
        let edge_distance = sg_general.add(double("edge-distance", "Distance offset before reaching an edge.", 0.30).slider(0.00, 0.30).decimal_places(2).visible({ let sneak = sneak.clone(); move || sneak.get() }));
        let render_edge_distance = sg_render.add(boolean("render", "Render edge distance helper.", false).visible({ let sneak = sneak.clone(); move || sneak.get() }));
        let render_player_box = sg_render.add(boolean("render-player-box", "Render player box helper.", false).visible({ let sneak = sneak.clone(); let render_edge_distance = render_edge_distance.clone(); move || sneak.get() && render_edge_distance.get() }));
        Set { fall_distance, sneak, safe_sneak, sneak_sprint, edge_distance, render_edge_distance, render_player_box }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "safe-walk", "Prevents you from walking off blocks."), SafeWalk::new);
}

// ---- behaviour
struct SafeWalk {
    s: Set,
}

impl SafeWalk {
    fn new(settings: &Settings) -> Self {
        SafeWalk { s: Set::new(settings) }
    }
    /// `getAdjustedPlayerBox`.
    fn adjusted(&self, me: Me, b: [f64; 6]) -> [f64; 6] {
        let edge = self.s.edge_distance.get();
        [b[0] + edge, b[1] - me.attribute("minecraft:step_height"), b[2] + edge, b[3] - edge, b[4], b[5] - edge]
    }
}

impl Behaviour for SafeWalk {
    fn clip_at_ledge(&mut self, _: &Module, me: Me, clip: &mut Option<bool>) {
        let p = me.body();
        let least = self.s.fall_distance.get();
        if least > 1 {
            match me.surface() {
                Some(surface) => {
                    if p.block_pos()[1] - surface < least {
                        return;
                    }
                }
                None => {
                    let to = [p.pos[0], f64::from(me.min_y()), p.pos[2]];
                    if let Some(hit) = me.clip(p.pos, to, ClipBlock::Collider, ClipFluid::Water) {
                        if ((p.pos[1] - f64::from(hit.block[1] + 1)) as i32) < least {
                            return;
                        }
                    }
                }
            }
        }
        if self.s.sneak.get() {
            let sprinting = !self.s.sneak_sprint.get() && keys::is_down(keys::SPRINT);
            let close = me.no_collision(self.adjusted(me, p.bounds())) && p.on_ground;
            if !sprinting {
                if close {
                    keys::press_shift();
                } else if self.s.safe_sneak.get() {
                    *clip = Some(true);
                }
            }
        } else if !p.shift {
            *clip = Some(true);
        }
    }
    fn render_3d(&mut self, _: &Module, _: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        if !self.s.sneak.get() || !self.s.render_edge_distance.get() {
            return;
        }
        let Some(me) = me() else { return };
        let b = me.body().bounds();
        let a = self.adjusted(me, b);
        let blue = rgba(0, 0, 255, 255);
        let mut r = Renderer3D::default();
        let corners = |b: [f64; 6]| ([b[0], b[1], b[2]], [b[3], b[4], b[5]]);
        let (lo, hi) = corners(a);
        r.boxed(lo, hi, blue, rgba(255, 0, 0, 255), ShapeMode::Lines, 0);
        if self.s.render_player_box.get() {
            let (lo, hi) = corners(b);
            r.boxed(lo, hi, blue, rgba(0, 255, 0, 255), ShapeMode::Lines, 0);
        }
        r.flush(&mut *event.draw);
    }
}
