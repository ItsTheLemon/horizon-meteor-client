//! `systems.modules.render.VoidESP`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, ShapeMode, dir, rgba};
use crate::settings::{Setting, Settings, boolean, color, int};
use mod_api::ClientHost;

struct VoidEsp {
    air_only: Setting<bool>,
    radius: Setting<i32>,
    height: Setting<i32>,
    nether_roof: Setting<bool>,
    mode: Setting<ShapeMode>,
    side: Setting<Color>,
    line: Setting<Color>,
    holes: Vec<([i32; 3], i32)>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "void-esp", "Renders holes in bedrock layers that lead to the void."),
        |s: &Settings| {
            let g = s.default_group();
            let r = s.group("Render");
            VoidEsp {
                air_only: g.add(boolean("air-only", "Checks bedrock only for air blocks.", false)),
                radius: g.add(int("horizontal-radius", "Horizontal radius in which to search for holes.", 64).min(0).slider_max(256)),
                height: g.add(int("hole-height", "The minimum hole height to be rendered.", 1).min(1).slider(1, 5)),
                nether_roof: g.add(boolean("nether-roof", "Check for holes in nether roof.", true)),
                mode: r.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both)),
                side: r.add(color("fill-color", "The color that fills holes in the void.", rgba(225, 25, 25, 50))),
                line: r.add(color("line-color", "The color to draw lines of holes to the void.", rgba(225, 25, 255, 255))),
                holes: Vec::new(),
            }
        },
    );
}

impl Behaviour for VoidEsp {
    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        self.holes.clear();
        let Some(level) = host.client_session().client_level() else { return };
        let dimension = level.dimension().id(host).unwrap_or_default();
        if dimension == "minecraft:the_end" {
            return;
        }
        let nether = dimension == "minecraft:the_nether";
        let Some(p) = crate::utils::me(host).and_then(|e| e.position(host)) else { return };
        let Some((min_y, _)) = level.height(host) else { return };
        let (px, pz) = (p[0].floor() as i32, p[2].floor() as i32);
        let radius = self.radius.get();
        let (height, air_only) = (self.height.get(), self.air_only.get());
        // an unloaded column answers None: wrong, as in Java
        let wrong = |pos: [i32; 3]| match level.block(host, pos) {
            None => true,
            Some(b) => {
                let id = b.id(host);
                if air_only { id != "minecraft:air" } else { id == "minecraft:bedrock" }
            }
        };
        let is_hole = |x: i32, z: i32, roof: bool| (0..height).all(|i| !wrong([x, if roof { 127 - i } else { min_y + i }, z]));
        let exclude = |x: i32, z: i32, roof: bool| {
            let mut e = 0;
            for ([dx, dz], bit) in [([1, 0], dir::EAST), ([0, -1], dir::NORTH), ([0, 1], dir::SOUTH), ([-1, 0], dir::WEST)] {
                if is_hole(x + dx, z + dz, roof) {
                    e |= bit;
                }
            }
            e
        };
        for x in px - radius..=px + radius {
            for z in pz - radius..=pz + radius {
                if is_hole(x, z, false) {
                    self.holes.push(([x, min_y, z], exclude(x, z, false)));
                }
                if self.nether_roof.get() && nether && is_hole(x, z, true) {
                    self.holes.push(([x, 127, z], exclude(x, z, true)));
                }
            }
        }
    }

    fn render_3d(&mut self, _: &Module, _: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let mut r = Renderer3D::default();
        for &(pos, exclude) in &self.holes {
            r.block(pos, self.side.get(), self.line.get(), self.mode.get(), exclude);
        }
        r.flush(&mut *event.draw);
    }
}
