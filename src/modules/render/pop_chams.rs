//! `systems.modules.render.PopChams`. The popped player's model is read from the game in
//! `native/chams.rs`, at the next frame after the totem's packet.
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, ShapeMode, rgba};
use crate::settings::{Setting, Settings, boolean, color, double};
use mod_api::ClientHost;
use std::cell::RefCell;
use std::time::Instant;

/// `EntityEvent.PROTECTED_FROM_DEATH`.
const TOTEM: i8 = 35;

/// One face of the model, from the player's feet.
pub type Face = [[f32; 3]; 4];

struct Ghost {
    player: u128,
    feet: [f64; 3],
    faces: Vec<Face>,
    timer: f64,
    scale: f64,
}

/// A totem popped: the player's id, and whether its other ghosts go.
#[derive(Clone, Copy)]
pub struct Popped {
    pub id: u32,
    pub only_one: bool,
}

thread_local! {
    static POPPED: RefCell<Vec<Popped>> = const { RefCell::new(Vec::new()) };
    static GHOSTS: RefCell<Vec<Ghost>> = const { RefCell::new(Vec::new()) };
}

struct PopChams {
    only_one: Setting<bool>,
    render_time: Setting<f64>,
    y_modifier: Setting<f64>,
    scale_modifier: Setting<f64>,
    fade_out: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    side_color: Setting<Color>,
    line_color: Setting<Color>,
    last: Option<Instant>,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Render, "pop-chams", "Renders a ghost where players pop totem."), |settings: &Settings| {
        let g = settings.default_group();
        PopChams {
            only_one: g.add(boolean("only-one", "Only allow one ghost per player.", false)),
            render_time: g.add(double("render-time", "How long the ghost is rendered in seconds.", 1.0).min(0.1).slider_max(6.0)),
            y_modifier: g.add(
                double("y-modifier", "How much should the Y position of the ghost change per second.", 0.75).slider(-4.0, 4.0),
            ),
            scale_modifier: g.add(
                double("scale-modifier", "How much should the scale of the ghost change per second.", -0.25).slider(-4.0, 4.0),
            ),
            fade_out: g.add(boolean("fade-out", "Fades out the color.", true)),
            shape_mode: g.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both)),
            side_color: g.add(color("side-color", "The side color.", rgba(255, 255, 255, 25))),
            line_color: g.add(color("line-color", "The line color.", rgba(255, 255, 255, 127))),
            last: None,
        }
    });
}

/// The players whose model is to be read now.
pub fn take_popped() -> Vec<Popped> {
    POPPED.with_borrow_mut(std::mem::take)
}

/// Their model, posed as in that moment.
pub fn add(popped: Popped, player: u128, feet: [f64; 3], faces: Vec<Face>) {
    GHOSTS.with_borrow_mut(|ghosts| {
        if popped.only_one {
            ghosts.retain(|g| g.player != player);
        }
        ghosts.push(Ghost { player, feet, faces, timer: 0.0, scale: 1.0 });
    });
}

impl Behaviour for PopChams {
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        POPPED.take();
        GHOSTS.take();
        self.last = None;
    }

    fn entity_event(&mut self, _: &Module, host: &mut dyn ClientHost, id: u32, event: i8) {
        if event != TOTEM || crate::utils::me(host).is_some_and(|p| p.id() == id) {
            return;
        }
        // whether it is a player is known where its model is read
        POPPED.with_borrow_mut(|p| p.push(Popped { id, only_one: self.only_one.get() }));
    }

    fn render_3d(&mut self, _: &Module, _: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let now = Instant::now();
        let frame_time = self.last.replace(now).map_or(0.0, |t| (now - t).as_secs_f64());
        let time = self.render_time.get();
        let mode = self.shape_mode.get();
        GHOSTS.with_borrow_mut(|ghosts| {
            ghosts.retain_mut(|g| {
                g.timer += frame_time;
                if g.timer > time {
                    return false;
                }
                g.feet[1] += self.y_modifier.get() * frame_time;
                g.scale += self.scale_modifier.get() * frame_time;
                let faded = |mut c: Color| {
                    if self.fade_out.get() {
                        c.a = (f64::from(c.a) * (1.0 - g.timer / time)) as i32;
                    }
                    c
                };
                let (side, line) = (faded(self.side_color.get()), faded(self.line_color.get()));
                let mut r = Renderer3D::default();
                for face in &g.faces {
                    let at = face.map(|v| std::array::from_fn(|i| g.feet[i] + f64::from(v[i]) * g.scale));
                    r.side(at, side, line, mode);
                }
                r.flush(&mut *event.draw);
                true
            });
        });
    }
}
