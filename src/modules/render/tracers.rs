//! `systems.modules.render.Tracers`.
use crate::gui::render::Renderer;
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, col, rgba, with_alpha};
use crate::settings::{ListOf, Setting, Settings, boolean, color, double, int, list};
use crate::utils;
use mod_api::{ClientHost, DrawContext, EntityRef, MobCategory, SubmitCustomGeometryEvent};
use std::time::Instant;

crate::meteor_enum!(
    enum TracerStyle { Lines => "Lines", Offscreen => "Offscreen" }
);
crate::meteor_enum!(
    enum Target { Head => "Head", Body => "Body", Feet => "Feet" }
);

struct Tracers {
    entities: Setting<Vec<String>>,
    ignore_self: Setting<bool>,
    ignore_friends: Setting<bool>,
    show_invis: Setting<bool>,
    style: Setting<TracerStyle>,
    target: Setting<Target>,
    stem: Setting<bool>,
    max_dist: Setting<i32>,
    distance_offscreen: Setting<i32>,
    size_offscreen: Setting<i32>,
    blink_offscreen: Setting<bool>,
    blink_offscreen_speed: Setting<f64>,
    distance: Setting<bool>,
    friend_override: Setting<bool>,
    players_color: Setting<Color>,
    animals_color: Setting<Color>,
    water_animals_color: Setting<Color>,
    monsters_color: Setting<Color>,
    ambient_color: Setting<Color>,
    misc_color: Setting<Color>,
    count: usize,
    init: Instant,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Render, "tracers", "Displays tracer lines to specified entities."), Tracers::new);
}

impl Tracers {
    fn new(settings: &Settings) -> Self {
        let general = settings.default_group();
        let appearance = settings.group("Appearance");
        let colors = settings.group("Colors");

        let entities = general.add(list(ListOf::EntityType, "entities", "Select specific entities.", &["minecraft:player"]));
        let ignore_self = general.add(boolean("ignore-self", "Doesn't draw tracers to yourself when in third person or freecam.", false));
        let ignore_friends = general.add(boolean("ignore-friends", "Doesn't draw tracers to friends.", false));
        let show_invis = general.add(boolean("show-invisible", "Shows invisible entities.", true));

        let style = appearance.add(TracerStyle::setting("style", "What display mode should be used", TracerStyle::Lines));
        let s = style.clone();
        let target = appearance.add(
            Target::setting("target", "What part of the entity to target.", Target::Body).visible(move || s.get() == TracerStyle::Lines),
        );
        let s = style.clone();
        let stem = appearance.add(
            boolean("stem", "Draw a line through the center of the tracer target.", true).visible(move || s.get() == TracerStyle::Lines),
        );
        let max_dist = appearance.add(int("max-distance", "Maximum distance for tracers to show.", 256).min(0).slider_max(256));
        let s = style.clone();
        let distance_offscreen = appearance.add(
            int("distance-offscreen", "Offscreen's distance from center.", 200)
                .min(0)
                .slider_max(500)
                .visible(move || s.get() == TracerStyle::Offscreen),
        );
        let s = style.clone();
        let size_offscreen = appearance.add(
            int("size-offscreen", "Offscreen's size.", 10).min(2).slider_max(50).visible(move || s.get() == TracerStyle::Offscreen),
        );
        let s = style.clone();
        let blink_offscreen = appearance.add(
            boolean("blink-offscreen", "Make offscreen Blink.", true).visible(move || s.get() == TracerStyle::Offscreen),
        );
        let (s, b) = (style.clone(), blink_offscreen.clone());
        let blink_offscreen_speed = appearance.add(
            double("blink-offscreen-speed", "Offscreen's blink speed.", 4.0)
                .min(1)
                .slider_max(15)
                .visible(move || s.get() == TracerStyle::Offscreen && b.get()),
        );

        let distance = colors.add(boolean("distance-colors", "Changes the color of tracers depending on distance.", false));
        let (d, f) = (distance.clone(), ignore_friends.clone());
        let friend_override = colors.add(
            boolean("show-friend-colors", "Whether or not to override the distance color of friends with the friend color.", true)
                .visible(move || d.get() && !f.get()),
        );
        let plain = |name, description, c| {
            let d = distance.clone();
            colors.add(color(name, description, c).visible(move || !d.get()))
        };
        let players_color = plain("players-colors", "The player's color.", rgba(205, 205, 205, 127));
        let animals_color = plain("animals-color", "The animal's color.", rgba(145, 255, 145, 127));
        let water_animals_color = plain("water-animals-color", "The water animal's color.", rgba(145, 145, 255, 127));
        let monsters_color = plain("monsters-color", "The monster's color.", rgba(255, 145, 145, 127));
        let ambient_color = plain("ambient-color", "The ambient color.", rgba(75, 75, 75, 127));
        let misc_color = plain("misc-color", "The misc color.", rgba(145, 145, 145, 127));

        Tracers {
            entities,
            ignore_self,
            ignore_friends,
            show_invis,
            style,
            target,
            stem,
            max_dist,
            distance_offscreen,
            size_offscreen,
            blink_offscreen,
            blink_offscreen_speed,
            distance,
            friend_override,
            players_color,
            animals_color,
            water_animals_color,
            monsters_color,
            ambient_color,
            misc_color,
            count: 0,
            init: Instant::now(),
        }
    }

    /// The entities to draw to, with their colours.
    fn targets(&self, host: &dyn ClientHost, camera: [f64; 3]) -> Vec<(EntityRef, Color)> {
        let me = host.local_player().map(|p| p.entity());
        let my_position = me.and_then(|e| e.position(host)).unwrap_or(camera);
        let freecam = crate::modules::get("freecam").is_some_and(|m| m.is_active());
        let max = self.max_dist.get() as f64;
        let wanted = self.entities.get();
        let mut out = Vec::new();
        for e in utils::entities(host) {
            let Some(pos) = e.position(host) else { continue };
            if utils::squared_distance(my_position, pos) > max * max || (me == Some(e) && (!freecam || self.ignore_self.get())) {
                continue;
            }
            let kind = utils::kind(host, e);
            if !wanted.contains(&kind) || !utils::in_render_distance(host, camera, pos) {
                continue;
            }
            let player = kind == "minecraft:player";
            if self.ignore_friends.get() && player && utils::is_friend(host, e) {
                continue;
            }
            if !self.show_invis.get() && e.is_invisible(host) == Some(true) {
                continue;
            }
            out.push((e, self.color(host, camera, e, player)));
        }
        out
    }

    fn color(&self, host: &dyn ClientHost, camera: [f64; 3], e: EntityRef, player: bool) -> Color {
        if self.distance.get() {
            if self.friend_override.get() && player && utils::is_friend(host, e) {
                return crate::systems::config::get().friend_color.get();
            }
            return utils::color_from_distance(utils::distance_to_camera(host, camera, e));
        }
        if player {
            return utils::player_color(host, e, self.players_color.get());
        }
        match utils::category(host, e) {
            Some(MobCategory::Creature) => self.animals_color.get(),
            Some(
                MobCategory::WaterAmbient | MobCategory::WaterCreature | MobCategory::UndergroundWaterCreature | MobCategory::Axolotls,
            ) => self.water_animals_color.get(),
            Some(MobCategory::Monster) => self.monsters_color.get(),
            Some(MobCategory::Ambient) => self.ambient_color.get(),
            _ => self.misc_color.get(),
        }
    }

    fn blink(&self) -> f64 {
        let duration = (self.init.elapsed().as_millis() as f64) * (self.blink_offscreen_speed.get() / 4.0);
        ((duration % 1000.0) - 500.0).abs() / 500.0
    }
}

impl Behaviour for Tracers {
    fn render_3d(&mut self, _: &Module, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        if self.style.get() == TracerStyle::Offscreen || utils::hud_hidden() {
            return;
        }
        let camera = event.view.camera;
        let partial = event.view.partial_tick;
        let center = utils::screen_center(host, event.view);
        let mut r = Renderer3D::default();
        let targets = self.targets(host, camera);
        self.count = targets.len();
        for (e, c) in targets {
            let (Some(p), Some([min, max])) = (utils::lerped_position(host, e, partial), e.bounding_box(host)) else { continue };
            let height = max[1] - min[1];
            let y = match self.target.get() {
                Target::Head => p[1] + height,
                Target::Body => p[1] + height / 2.0,
                Target::Feet => p[1],
            };
            r.line(center, [p[0], y, p[2]], c);
            if self.stem.get() {
                let feet = e.position(host).map_or(p[1], |p| p[1]);
                r.line([p[0], feet, p[2]], [p[0], feet + height, p[2]], c);
            }
        }
        r.flush(event.draw);
    }

    fn render_2d(&mut self, _: &Module, host: &dyn ClientHost, draw: &mut dyn DrawContext) {
        if self.style.get() != TracerStyle::Offscreen || utils::hud_hidden() {
            return;
        }
        let Some(camera) = host.camera() else { return };
        let window = utils::window(host);
        let center = [window[0] / 2.0, window[1] / 2.0];
        let targets = self.targets(host, camera.position);
        self.count = 0;
        let mut r = Renderer::new();
        let size = self.size_offscreen.get() as f64;
        let from_center = self.distance_offscreen.get() as f64;
        for (e, mut c) in targets {
            if self.blink_offscreen.get() {
                c = with_alpha(c, (c.a as f64 * self.blink()) as i32);
            }
            let Some(old) = e.previous_position(host) else { continue };
            let [x, y, w] = utils::to_screen(&camera, window, old);
            if w > 0.0 && x > 0.0 && x < window[0] && y > 0.0 && y < window[1] {
                continue;
            }
            // the angle from the screen's middle towards the entity
            let mut yaw = (center[1] - y).atan2(center[0] - x).to_degrees();
            if yaw < 0.0 {
                yaw += 360.0;
            }
            let angle = (yaw + 180.0).to_radians();
            let at = [center[0] + from_center * angle.cos(), center[1] + from_center * angle.sin()];
            let mut points = [[at[0] - size, at[1] - size], [at[0] + size * 0.73205, at[1]], [at[0] - size, at[1] + size]];
            rotate(&mut points, angle);
            r.triangle([points[2], points[1], points[0]], col(c));
            self.count += 1;
        }
        r.finish(draw, host, crate::gui::gui_scale(host));
    }

    fn info_string(&self) -> Option<String> {
        Some(self.count.to_string())
    }
}

fn rotate(points: &mut [[f64; 2]; 3], theta: f64) {
    let c = [0, 1].map(|i| (points[0][i] + points[1][i] + points[2][i]) / 3.0);
    let (sin, cos) = theta.sin_cos();
    for p in points {
        let (x, y) = (p[0] - c[0], p[1] - c[1]);
        *p = [x * cos - y * sin + c[0], x * sin + y * cos + c[1]];
    }
}
