//! `systems.modules.render.LogoutSpots`.
use crate::gui::font::Writer;
use crate::gui::nametag;
use crate::gui::render::Renderer;
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, ShapeMode, rgba};
use crate::settings::{Setting, Settings, boolean, color, double};
use crate::utils;
use mod_api::{ClientHost, DrawContext};
use std::collections::{HashMap, HashSet};

/// What Java's `lastPlayers` references still hold when a player leaves.
#[derive(Clone)]
struct Seen {
    uuid: u128,
    name: String,
    min: [f64; 3],
    max: [f64; 3],
    health: Option<i32>,
    max_health: Option<i32>,
}

struct LogoutSpots {
    scale: Setting<f64>,
    full_height: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    side_color: Setting<Color>,
    line_color: Setting<Color>,
    name_color: Setting<Color>,
    name_background: Setting<Color>,

    spots: Vec<Seen>,
    /// The tab list as last looked at: profile name to uuid.
    listed: HashMap<String, u128>,
    members: HashMap<u128, Seen>,
    present: HashSet<u128>,
    timer: i32,
    dimension: String,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "logout-spots", "Displays a box where another player has logged out at."),
        LogoutSpots::new,
    );
}

impl LogoutSpots {
    fn new(settings: &Settings) -> LogoutSpots {
        let general = settings.default_group();
        let render = settings.group("Render");
        LogoutSpots {
            scale: general.add(double("scale", "The scale.", 1.0).min(0.0)),
            full_height: general.add(boolean("full-height", "Displays the height as the player's full height.", true)),
            shape_mode: render.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both)),
            side_color: render.add(color("side-color", "The side color.", rgba(255, 0, 255, 55))),
            line_color: render.add(color("line-color", "The line color.", rgba(255, 0, 255, 255))),
            name_color: render.add(color("name-color", "The name color.", rgba(255, 255, 255, 255))),
            name_background: render.add(color("name-background-color", "The name background color.", rgba(0, 0, 0, 75))),
            spots: Vec::new(),
            listed: HashMap::new(),
            members: HashMap::new(),
            present: HashSet::new(),
            timer: 0,
            dimension: String::new(),
        }
    }
}

fn tab(host: &dyn ClientHost) -> HashMap<String, u128> {
    let entries = host.client_session().client_tab_list().map(|l| l.entries).unwrap_or_default();
    entries.into_iter().map(|e| (e.name.to_string(), e.uuid)).collect()
}

fn dimension(host: &dyn ClientHost) -> String {
    host.client_session().client_level().and_then(|l| l.dimension().id(host)).unwrap_or_default()
}

/// The player entities now in the level.
fn players(host: &dyn ClientHost, listed: &HashMap<String, u128>) -> Vec<Seen> {
    utils::entities(host)
        .into_iter()
        .filter(|e| utils::kind(host, *e) == "minecraft:player")
        .filter_map(|e| {
            let name = e.name(host)?.to_string();
            let uuid = *listed.get(&name)?;
            let [min, max] = e.bounding_box(host)?;
            let absorption = crate::mobs::absorption(host, e);
            let round = |h: Option<f32>| h.map(|h| (h + absorption).round() as i32);
            Some(Seen {
                uuid,
                name,
                min,
                max,
                health: round(crate::mobs::health(host, e)),
                max_health: round(crate::mobs::max_health(host, e)),
            })
        })
        .collect()
}

impl Behaviour for LogoutSpots {
    fn on_activate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        self.listed = tab(&*host);
        let now = players(&*host, &self.listed);
        self.present = now.iter().map(|p| p.uuid).collect();
        self.members = now.into_iter().map(|p| (p.uuid, p)).collect();
        self.timer = 10;
        self.dimension = dimension(&*host);
    }

    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.spots.clear();
        self.listed.clear();
    }

    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let host = &*host;
        let listed = tab(host);
        // names for bodies that outlive their tab entry come from the old list too
        let mut names = self.listed.clone();
        names.extend(listed.clone());
        let now = players(host, &names);
        // `EntityAddedEvent`: a player who appears again takes their spot with them
        for p in &now {
            if !self.present.contains(&p.uuid) {
                self.spots.retain(|s| s.uuid != p.uuid);
            }
            if let Some(member) = self.members.get_mut(&p.uuid) {
                let (health, max_health) = (p.health.or(member.health), p.max_health.or(member.max_health));
                *member = Seen { health, max_health, ..p.clone() };
            }
        }
        self.present = now.iter().map(|p| p.uuid).collect();
        let refresh = |members: &mut HashMap<u128, Seen>| {
            let old = std::mem::take(members);
            for p in &now {
                let mut seen = p.clone();
                seen.health = seen.health.or_else(|| old.get(&p.uuid).and_then(|o| o.health));
                seen.max_health = seen.max_health.or_else(|| old.get(&p.uuid).and_then(|o| o.max_health));
                members.insert(seen.uuid, seen);
            }
        };

        if listed.len() != self.listed.len() {
            for (name, uuid) in &self.listed {
                if listed.contains_key(name) {
                    continue;
                }
                if let Some(seen) = self.members.get(uuid) {
                    self.spots.retain(|s| s.uuid != seen.uuid);
                    self.spots.push(seen.clone());
                }
            }
            self.listed = listed;
            refresh(&mut self.members);
        }

        if self.timer <= 0 {
            refresh(&mut self.members);
            self.timer = 10;
        } else {
            self.timer -= 1;
        }

        let dimension = dimension(host);
        if dimension != self.dimension {
            self.spots.clear();
        }
        self.dimension = dimension;
    }

    fn render_3d(&mut self, _: &Module, _: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let (side, line, mode) = (self.side_color.get(), self.line_color.get(), self.shape_mode.get());
        let mut r = Renderer3D::default();
        for s in &self.spots {
            if self.full_height.get() {
                r.boxed(s.min, s.max, side, line, mode, 0);
            } else {
                // Java passes z for both ends (`sideHorizontal(x, y, z, x + xWidth, z, ...)`)
                let (a, b) = (s.min, [s.max[0], s.min[1], s.min[2]]);
                r.side([a, a, b, b], side, line, mode);
            }
        }
        r.flush(&mut *event.draw);
    }

    fn render_2d(&mut self, _: &Module, host: &dyn ClientHost, draw: &mut dyn DrawContext) {
        let Some(camera) = host.camera() else { return };
        let window = utils::window(host);
        let range = (utils::render_distance(host) * 16) as f64;
        let mut r = Renderer::new();
        for s in &self.spots {
            let corner = [s.min[0], s.min[1], s.min[2]];
            if utils::squared_distance(camera.position, corner) > range * range {
                continue;
            }
            let pos = [(s.min[0] + s.max[0]) / 2.0, s.max[1] + 0.5, (s.min[2] + s.max[2]) / 2.0];
            let Some((at, scale)) = nametag::to_2d(&camera, window, pos, self.scale.get(), true) else { continue };
            let health_text = s.health.map_or_else(String::new, |h| format!(" {h}"));
            let percentage = match (s.health, s.max_health) {
                (Some(h), Some(m)) => h as f64 / m as f64,
                _ => 1.0,
            };
            let health_color = if percentage <= 0.333 {
                rgba(225, 25, 25, 255)
            } else if percentage <= 0.666 {
                rgba(225, 105, 25, 255)
            } else {
                rgba(25, 225, 25, 255)
            };
            let (name_color, background) = (self.name_color.get(), self.name_background.get());
            let idle = Writer::idle();
            let i = idle.width(&s.name, false) / 2.0 + idle.width(&health_text, false) / 2.0;
            nametag::around(&mut r, at, scale, |r| {
                r.quad(-i, 0.0, i * 2.0, idle.height(false), background);
                let big = Writer::begin_big(1.0);
                let x = big.render(r, &s.name, -i, 0.0, name_color, false);
                big.render(r, &health_text, x, 0.0, health_color, false);
            });
        }
        r.finish(draw, host, crate::gui::gui_scale(host));
    }

    fn info_string(&self) -> Option<String> {
        Some(self.spots.len().to_string())
    }
}
