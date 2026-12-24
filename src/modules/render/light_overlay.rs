//! `systems.modules.render.LightOverlay`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, rgba};
use crate::settings::{Setting, Settings, boolean, color, int};
use mod_api::{BlockMetadata, BlockState, ClientHost, HostBlockStates, LightLayer};

struct LightOverlay {
    horizontal: Setting<i32>,
    vertical: Setting<i32>,
    see_through: Setting<bool>,
    light_level: Setting<i32>,
    color: Setting<Color>,
    potential: Setting<Color>,
    /// (block, potential only)
    crosses: Vec<([i32; 3], bool)>,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Render, "light-overlay", "Shows blocks where mobs can spawn."), |s: &Settings| {
        let g = s.default_group();
        let c = s.group("Colors");
        LightOverlay {
            horizontal: g.add(int("horizontal-range", "Horizontal range in blocks.", 8).min(0)),
            vertical: g.add(int("vertical-range", "Vertical range in blocks.", 4).min(0)),
            see_through: g.add(boolean("see-through-blocks", "Allows you to see the lines through blocks.", false)),
            light_level: g.add(int("light-level", "Which light levels to render. Old spawning light: 7.", 0).min(0).slider_max(15)),
            color: c.add(color("color", "Color of places where mobs can currently spawn.", rgba(225, 25, 25, 255))),
            potential: c.add(color(
                "potential-color",
                "Color of places where mobs can potentially spawn (eg at night).",
                rgba(225, 225, 25, 255),
            )),
            crosses: Vec::new(),
        }
    });
}

/// `BlockUtils.isValidSpawnBlock`.
fn spawnable_floor(host: &dyn ClientHost, state: BlockState) -> bool {
    let states = host.block_states();
    let Ok(id) = states.name(state.block()).map(str::to_owned) else { return false };
    let name = id.strip_prefix("minecraft:").unwrap_or(&id);
    // TransparentBlock and ScaffoldingBlock
    if matches!(name, "bedrock" | "barrier" | "glass" | "tinted_glass" | "scaffolding")
        || name.ends_with("stained_glass")
        || name.ends_with("copper_grate")
    {
        return false;
    }
    if matches!(name, "soul_sand" | "mud") {
        return true;
    }
    let is = |property: &str, value: &str| state.property(&states, property).ok().flatten() == Some(value);
    if (name.ends_with("_slab") && is("type", "top")) || (name.ends_with("_stairs") && is("half", "top")) {
        return true;
    }
    states.is_solid_render(state) == Some(true)
}

impl Behaviour for LightOverlay {
    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let mut crosses = Vec::new();
        let limit = self.light_level.get();
        let host: &dyn ClientHost = host;
        let Some(level) = host.client_session().client_level() else { return };
        let states = host.block_states();
        crate::utils::block_iterator(host, self.horizontal.get(), self.vertical.get(), |pos, state| {
            let Ok(name) = states.name(state.block()) else { return };
            let air = matches!(name, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air");
            let snow = name == "minecraft:snow" && state.property(&states, "layers").ok().flatten() == Some("1");
            if !air && !snow {
                return;
            }
            let Some(below) = level.block_state(host, [pos[0], pos[1] - 1, pos[2]]) else { return };
            if !spawnable_floor(host, below) {
                return;
            }
            let light = |layer| level.brightness(host, layer, pos).unwrap_or(0);
            if light(LightLayer::Block) > limit {
                return;
            }
            crosses.push((pos, light(LightLayer::Sky) > limit));
        });
        self.crosses = crosses;
    }

    fn render_3d(&mut self, _: &Module, _: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        if self.crosses.is_empty() {
            return;
        }
        let mut r = Renderer3D::default();
        for &(pos, potential) in &self.crosses {
            let c = if potential { self.potential.get() } else { self.color.get() };
            let [x, y, z] = pos.map(f64::from);
            let y = y + 0.0075;
            r.line([x, y, z], [x + 1.0, y, z + 1.0], c);
            r.line([x + 1.0, y, z], [x, y, z + 1.0], c);
        }
        if self.see_through.get() {
            r.flush(&mut *event.draw);
        } else {
            r.flush_tested(&mut *event.draw);
        }
    }
}
