//! `systems.modules.player.AirPlace`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, ShapeMode, rgba};
use crate::settings::{Setting, Settings, boolean, color, double};
use crate::{interact, inv, motion, place, utils};
use mod_api::{ClientHost, ClipBlock, ClipFluid, HostBlockStates, ItemStack};

struct AirPlace {
    render: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    side_color: Setting<Color>,
    line_color: Setting<Color>,
    custom_range: Setting<bool>,
    range: Setting<f64>,
    hit: Option<[i32; 3]>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "air-place", "Places a block where your crosshair is pointing at."),
        |settings: &Settings| {
            let general = settings.default_group();
            let sg_range = settings.group("Range");
            let render = general.add(boolean(
                "render",
                "Renders a block overlay where the obsidian will be placed.",
                true,
            ));
            let shape_mode = general.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both));
            let side_color = general.add(color(
                "side-color",
                "The color of the sides of the blocks being rendered.",
                rgba(204, 0, 0, 10),
            ));
            let line_color = general.add(color(
                "line-color",
                "The color of the lines of the blocks being rendered.",
                rgba(204, 0, 0, 255),
            ));
            let custom_range = sg_range.add(boolean("custom-range", "Use custom range for air place.", false));
            let custom = custom_range.clone();
            let range = sg_range.add(
                double("range", "Custom range to place at.", 5.0).min(0).slider_max(6).visible(move || custom.get()),
            );
            AirPlace { render, shape_mode, side_color, line_color, custom_range, range, hit: None }
        },
    );
}

fn placeable(host: &dyn ClientHost, stack: Option<&ItemStack>) -> bool {
    let Some(stack) = stack else { return false };
    let Some(id) = inv::id_of(host, stack.item()) else { return false };
    host.item_block(stack.item()).is_some()
        || id.ends_with("_spawn_egg")
        || (id == "minecraft:firework_rocket" && !motion::body().is_some_and(|p| p.fall_flying))
        || id == "minecraft:armor_stand"
}

fn in_hands(host: &dyn ClientHost) -> bool {
    [inv::selected(host), inv::OFFHAND].into_iter().any(|slot| placeable(host, inv::stack(host, slot).as_ref()))
}

impl Behaviour for AirPlace {
    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let host = &*host;
        if !in_hands(host) || host.crosshair_target().is_some() {
            return;
        }
        let reach = if self.custom_range.get() { self.range.get() } else { interact::block_reach(host) };
        // `getCameraEntity().pick(reach, 0, false)`: from the eyes a tick ago; a miss is a block too
        let hit = || {
            let camera = host.camera_entity()?;
            let mut eye = utils::lerped_position(host, camera, 0.0)?;
            eye[1] += f64::from(camera.eye_height(host)?);
            let [yaw, pitch] = host.local_rotation()?.map(|d| f64::from(d).to_radians());
            let look = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
            let end: [f64; 3] = std::array::from_fn(|i| eye[i] + look[i] * reach);
            let level = host.client_session().client_level()?;
            let hit = level.clip(host, eye, end, ClipBlock::Outline, ClipFluid::None);
            Some(hit.filter(|h| !h.miss).map_or(end.map(|c| c.floor() as i32), |h| h.block))
        };
        self.hit = hit();
    }

    fn interact_item(&mut self, _: &Module, host: &dyn ClientHost, offhand: bool) -> bool {
        let Some(pos) = self.hit else { return false };
        let slot = if offhand { inv::OFFHAND } else { inv::selected(host) };
        let Some(stack) = inv::stack(host, slot).filter(|s| placeable(host, Some(s))) else { return false };
        let block = host.item_block(stack.item());
        let check = block.is_some() || inv::is(host, Some(&stack), "minecraft:armor_stand");
        if !place::can_place_block(host, pos, check, block) {
            return false;
        }
        // `getMotionDirection().getOpposite()`
        let yaw = motion::body().map_or(0.0, |p| p.yaw);
        let face = match ((f64::from(yaw) / 90.0 + 0.5).floor() as i64).rem_euclid(4) {
            0 => [0, 0, -1],
            1 => [1, 0, 0],
            2 => [0, 0, 1],
            _ => [-1, 0, 0],
        };
        place::interact(pos, face, pos.map(|c| f64::from(c) + 0.5), offhand, true);
        true
    }

    fn render_3d(&mut self, _: &Module, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let Some(pos) = self.hit else { return };
        let replaceable = || {
            let state = host.client_session().client_level()?.block_state(host, pos)?;
            host.block_states().replaceable(state)
        };
        if host.crosshair_target().is_some() || replaceable() != Some(true) || !in_hands(host) || !self.render.get() {
            return;
        }
        let mut r = Renderer3D::default();
        r.block(pos, self.side_color.get(), self.line_color.get(), self.shape_mode.get(), 0);
        r.flush(&mut *event.draw);
    }
}
