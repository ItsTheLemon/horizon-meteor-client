//! `systems.modules.combat.AutoWeb`.
use super::surround::replaceable;
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, ShapeMode, rgba};
use crate::settings::{Setting, Settings, boolean, color, double};
use crate::utils::SortPriority;
use crate::{inv, place, player};
use mod_api::{ClientHost, EntityRef};

struct AutoWeb {
    place_range: Setting<f64>,
    walls_range: Setting<f64>,
    priority: Setting<SortPriority>,
    target_range: Setting<f64>,
    predict: Setting<bool>,
    ticks: Setting<f64>,
    doubles: Setting<bool>,
    rotate: Setting<bool>,
    render: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    side: Setting<Color>,
    line: Setting<Color>,
    positions: Vec<[i32; 3]>,
    target: Option<EntityRef>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "auto-web", "Automatically places webs on other players."),
        AutoWeb::new,
    );
}

/// The target's movement of the last tick, `ticks` times over.
pub fn predicted(host: &dyn ClientHost, target: EntityRef, ticks: Option<f64>) -> [f64; 3] {
    let at = target.position(host).unwrap_or_default();
    let before = target.previous_position(host).unwrap_or(at);
    std::array::from_fn(|i| at[i] + ticks.map_or(0.0, |t| (at[i] - before[i]) * t))
}

impl AutoWeb {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let r = settings.group("Render");
        let place_range =
            g.add(double("place-range", "The range at which webs can be placed.", 4.0).min(0).slider_max(6));
        let walls_range = g
            .add(double("walls-range", "Range in which to place webs when behind blocks.", 4.0).min(0).slider_max(6));
        let priority = g.add(SortPriority::setting(
            "target-priority",
            "How to filter targets within range.",
            SortPriority::LowestDistance,
        ));
        let target_range =
            g.add(double("target-range", "The maximum distance to target players.", 10.0).min(0).slider_max(30));
        let predict =
            g.add(boolean("predict-movement", "Predict target movement to account for ping.", true));
        let on = predict.clone();
        let ticks = g.add(
            double("ticks-to-predict", "How many ticks ahead we should predict for.", 10.0)
                .min(1)
                .slider_max(30)
                .visible(move || on.get()),
        );
        let doubles = g.add(boolean(
            "doubles",
            "Places webs in the target's upper hitbox as well as the lower hitbox.",
            false,
        ));
        let rotate = g.add(boolean("rotate", "Rotates towards the webs when placing.", true));
        let render = r.add(boolean("render", "Renders an overlay where webs are placed.", true));
        let on = render.clone();
        let shape_mode = r.add(
            ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both).visible(move || on.get()),
        );
        let (on, mode) = (render.clone(), shape_mode.clone());
        let side = r.add(
            color("side-color", "The side color of the placed web rendering.", rgba(239, 231, 244, 31))
                .visible(move || on.get() && mode.get().sides()),
        );
        let (on, mode) = (render.clone(), shape_mode.clone());
        let line = r.add(
            color("line-color", "The line color of the placed web rendering.", rgba(255, 255, 255, 255))
                .visible(move || on.get() && mode.get().lines()),
        );
        AutoWeb {
            place_range,
            walls_range,
            priority,
            target_range,
            predict,
            ticks,
            doubles,
            rotate,
            render,
            shape_mode,
            side,
            line,
            positions: Vec::new(),
            target: None,
        }
    }

    fn web(&mut self, host: &mut dyn ClientHost, pos: [i32; 3], webs: inv::Found) {
        let far = super::out_of_range(host, pos, player::center(pos), self.place_range.get(), self.walls_range.get());
        if replaceable(host, pos) && !far {
            place::place_at(host, pos, webs, self.rotate.get().then_some(0), true, false, true);
            self.positions.push(pos);
        }
    }
}

impl Behaviour for AutoWeb {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.target = None;
    }

    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.positions.clear();
    }

    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.positions.clear();
        let range = self.target_range.get();
        if player::is_bad_target(host, self.target, range) {
            self.target = player::player_target(host, range, self.priority.get());
            if player::is_bad_target(host, self.target, range) {
                return;
            }
        }
        let webs = inv::find_item_in_hotbar(host, &["minecraft:cobweb"]);
        let (true, Some(target)) = (webs.found(), self.target) else { return };
        let at = predicted(host, target, self.predict.get().then(|| self.ticks.get()));
        let pos = at.map(|c| c.floor() as i32);
        self.web(host, pos, webs);
        if self.doubles.get() {
            self.web(host, player::add(pos, [0, 1, 0]), webs);
        }
    }

    fn render_3d(&mut self, _m: &Module, _host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        if !self.render.get() || self.positions.is_empty() {
            return;
        }
        let mut r = Renderer3D::default();
        for &pos in &self.positions {
            r.block(pos, self.side.get(), self.line.get(), self.shape_mode.get(), 0);
        }
        r.flush(&mut *event.draw);
    }
}
