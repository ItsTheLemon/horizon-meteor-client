//! `systems.modules.render.Freecam`, with its mixins: `CameraMixin` (`camera_pose`,
//! `camera_detached`), `EntityMixin.turn` (`player_turn`), `MinecraftMixin.pick`
//! (`src/mixin/render/freecam_aim.rs`), the input it takes from the player (`movement_input`).
use crate::pathing;
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, double};
use mod_api::{CameraType, ClientHost, ClientOption, ClientOptionValue, ClipBlock, ClipFluid, MovementInputEvent};
use std::cell::Cell;

thread_local! {
    /// Where the crosshair picks from while active: position, yaw, pitch.
    static VIEW: Cell<Option<([f64; 3], f32, f32)>> = const { Cell::new(None) };
    /// The yaw and pitch of the last frame's camera.
    static POSE: Cell<Option<(f32, f32)>> = const { Cell::new(None) };
}

#[derive(Default)]
struct Keys {
    forward: bool,
    backward: bool,
    right: bool,
    left: bool,
    up: bool,
    down: bool,
    sprint: bool,
}

struct Freecam {
    speed: Setting<f64>,
    speed_scroll_sensitivity: Setting<f64>,
    stay_sneaking: Setting<bool>,
    toggle_on_damage: Setting<bool>,
    toggle_on_death: Setting<bool>,
    toggle_on_log: Setting<bool>,
    render_hands: Setting<bool>,
    rotate: Setting<bool>,
    static_view: Setting<bool>,
    click_to_path: Setting<bool>,
    double_click: Setting<bool>,
    /// `clickTs`, in milliseconds.
    last_click: i64,
    pos: [f64; 3],
    prev_pos: [f64; 3],
    yaw: f32,
    pitch: f32,
    last_yaw: f32,
    last_pitch: f32,
    speed_value: std::rc::Rc<std::cell::Cell<f64>>,
    /// Keys that were down when a screen opened: Java misses their release and keeps moving until the next press.
    held: [bool; 6],
    keys: Keys,
    /// Whether the player was sneaking when freecam took over; read with the first input.
    sneaking: Option<bool>,
    perspective: Option<CameraType>,
    bob_view: Option<bool>,
    health: f32,
    dimension: String,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Render, "freecam", "Allows the camera to move away from the player."), Freecam::new);
}

impl Freecam {
    fn new(settings: &Settings) -> Self {
        let general = settings.default_group();
        let pathing = settings.group("Pathing");
        let speed_value = std::rc::Rc::new(std::cell::Cell::new(1.0));
        let changed = speed_value.clone();
        let speed = general.add(double("speed", "Your speed while in freecam.", 1.0).min(0).on_changed(move |v| changed.set(*v)));
        let speed_scroll_sensitivity = general.add(
            double("speed-scroll-sensitivity", "Allows you to change speed value using scroll wheel. 0 to disable.", 0.0)
                .min(0)
                .slider_max(2),
        );
        let stay_sneaking = general.add(boolean(
            "stay-sneaking",
            "If you are sneaking when you enter freecam, whether your player should remain sneaking.",
            true,
        ));
        let toggle_on_damage = general.add(boolean("toggle-on-damage", "Disables freecam when you take damage.", false));
        let toggle_on_death = general.add(boolean("toggle-on-death", "Disables freecam when you die.", false));
        let toggle_on_log = general.add(boolean("toggle-on-log", "Disables freecam when you disconnect from a server.", true));
        // the chunks behind caves stay culled: no way to switch Horizon's culling off
        general.add(boolean("reload-chunks", "Disables cave culling.", true));
        let render_hands = general.add(boolean("show-hands", "Whether or not to render your hands in freecam.", true));
        let rotate = general.add(boolean("rotate", "Rotates to the block or entity you are looking at.", false));
        let static_view = general.add(boolean("static", "Disables settings that move the view.", true));
        let click_to_path = pathing.add(boolean("click-to-path", "Sets a pathfinding goal to any block/entity you click at.", false));
        let double_click = pathing.add(boolean("double-click", "Require two clicks to start pathing.", false));
        Freecam {
            speed,
            speed_scroll_sensitivity,
            stay_sneaking,
            toggle_on_damage,
            toggle_on_death,
            toggle_on_log,
            render_hands,
            rotate,
            static_view,
            click_to_path,
            double_click,
            last_click: 0,
            pos: [0.0; 3],
            prev_pos: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            last_yaw: 0.0,
            last_pitch: 0.0,
            speed_value,
            held: [false; 6],
            keys: Keys::default(),
            sneaking: None,
            perspective: None,
            bob_view: None,
            health: 0.0,
            dimension: String::new(),
        }
    }

    fn set_goal(&mut self, host: &dyn ClientHost) {
        let last = std::mem::replace(&mut self.last_click, crate::utils::millis());
        if self.double_click.get() && self.last_click - last > 500 {
            return;
        }
        let Some(camera) = host.camera() else { return };
        let (yaw, pitch) = (f64::from(camera.yaw).to_radians(), f64::from(camera.pitch).to_radians());
        let look = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
        let from = camera.position;
        let to = [0, 1, 2].map(|i| from[i] + look[i] * 256.0);
        if let Some(pos) = ray_cast_entity(host, from, to).or_else(|| ray_cast_block(host, from, to)) {
            pathing::move_to(host, pos, false);
        }
    }

    fn publish(&self) {
        VIEW.set(Some((self.pos, self.yaw, self.pitch)));
    }

    fn health(host: &dyn ClientHost) -> f32 {
        crate::utils::me(host).and_then(|e| host.living(e)).and_then(|l| l.health(host)).unwrap_or(0.0)
    }
}

/// `rayCastEntity`. Java hands 256 as the squared distance, so only entities within 16 blocks count.
fn ray_cast_entity(host: &dyn ClientHost, from: [f64; 3], to: [f64; 3]) -> Option<[i32; 3]> {
    let me = crate::utils::me(host);
    let mut nearest = (256.0, None);
    for e in crate::utils::entities(host) {
        let Some([lo, hi]) = e.bounding_box(host).filter(|_| Some(e) != me) else { continue };
        let inside = (0..3).all(|i| from[i] >= lo[i] && from[i] < hi[i]);
        let hit = crate::damage::clip_point(lo, hi, from, to);
        if inside {
            nearest = (0.0, Some(hit.unwrap_or(from)));
        } else if let Some(at) = hit {
            let d = crate::utils::squared_distance(from, at);
            if d < nearest.0 {
                nearest = (d, Some(at));
            }
        }
    }
    nearest.1.map(|p| p.map(|c| c.floor() as i32))
}

/// `rayCastBlock`: the block in front of the one hit.
fn ray_cast_block(host: &dyn ClientHost, from: [f64; 3], to: [f64; 3]) -> Option<[i32; 3]> {
    let hit = host.client_session().client_level()?.clip(host, from, to, ClipBlock::Visual, ClipFluid::SourceOnly)?;
    let step = crate::motion::normal(hit.face);
    (!hit.miss).then(|| [0, 1, 2].map(|i| hit.block[i] + step[i]))
}

/// `Vec3.directionFromRotation(0, yaw)`.
fn horizontal(yaw: f32) -> [f64; 2] {
    let r = (yaw as f64).to_radians();
    [-r.sin(), r.cos()]
}

/// What the crosshair picks from while freecam is on (the `aim` mixin).
pub fn aim() -> Option<([f64; 3], f32, f32)> {
    if !crate::modules::get("freecam").is_some_and(|m| m.is_active()) {
        return None;
    }
    VIEW.get()
}

/// The rotation the hands are drawn with while freecam is on (the `HandSway.to_world` mixin).
pub fn hand() -> Option<(f32, f32)> {
    aim().and(POSE.get())
}

/// `checkGuiMove()`: a screen is open and GUIMove does not let the keys through.
fn screen_takes_keys(host: &dyn ClientHost) -> bool {
    host.current_screen().is_some_and(|screen| {
        !crate::modules::is_active("gui-move") || crate::modules::movement::guimove::skip(host, Some(&screen))
    })
}

const MOVE_KEYS: [&str; 6] = ["key.forward", "key.back", "key.right", "key.left", "key.jump", "key.sneak"];

impl Behaviour for Freecam {
    fn key(&mut self, _: &Module, host: &mut dyn ClientHost, event: &mod_api::InputKeyEvent<'_>) {
        if event.action == mod_api::KeyAction::Release && self.held.contains(&true) && !screen_takes_keys(host) {
            for b in host.all_keybinds().iter().filter(|b| b.owner.is_empty() && b.key == event.key) {
                if let Some(i) = MOVE_KEYS.iter().position(|k| *k == b.id) {
                    self.held[i] = false;
                }
            }
        }
    }

    fn on_activate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let Some(camera) = host.camera() else { return };
        let [yaw, pitch] = host.local_rotation().unwrap_or([camera.yaw, camera.pitch]);
        if self.static_view.get() {
            self.bob_view = Some(host.graphics_options().view_bobbing);
            let _ = host.set_client_option(ClientOption::ViewBobbing, ClientOptionValue::Bool(false));
        }
        (self.yaw, self.pitch) = (yaw, pitch);
        let perspective = host.camera_type();
        self.perspective = Some(perspective);
        self.speed_value.set(self.speed.get());
        self.pos = camera.position;
        self.prev_pos = camera.position;
        if perspective == CameraType::ThirdPersonFront {
            self.yaw += 180.0;
            self.pitch *= -1.0;
        }
        (self.last_yaw, self.last_pitch) = (self.yaw, self.pitch);
        self.keys = Keys::default();
        self.held = [false; 6];
        self.sneaking = None;
        self.health = Self::health(host);
        self.dimension = camera.dimension.to_string();
        self.publish();
    }

    fn on_deactivate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if let Some(perspective) = self.perspective.take() {
            host.set_camera_type(perspective);
        }
        if let Some(bob) = self.bob_view.take() {
            let _ = host.set_client_option(ClientOption::ViewBobbing, ClientOptionValue::Bool(bob));
        }
        self.sneaking = None;
        VIEW.set(None);
        POSE.set(None);
        pathing::set_freecam(None);
    }

    fn mouse_button(&mut self, _: &Module, host: &mut dyn ClientHost, key: &str, pressed: bool) {
        // checkGuiMove
        if screen_takes_keys(host) {
            return;
        }
        if self.click_to_path.get() && pressed && host.all_keybinds().iter().any(|b| b.owner.is_empty() && b.id == "key.attack" && b.key == key) {
            self.set_goal(host);
        }
    }

    fn screen_opened(&mut self, _: &Module, _: &mut dyn ClientHost, _: &str) {
        self.prev_pos = self.pos;
        (self.last_yaw, self.last_pitch) = (self.yaw, self.pitch);
    }

    fn tick_post(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if host.camera_type() != CameraType::FirstPerson {
            host.set_camera_type(CameraType::FirstPerson);
        }

        let health = Self::health(host);
        let dimension = host.camera().map(|c| c.dimension.to_string()).unwrap_or_default();
        // the packets Java watches carry nothing readable here, so what they change is watched
        if !dimension.is_empty() && dimension != self.dimension {
            self.dimension = dimension;
            m.queue_toggle();
            m.info(host, "Toggled off because you changed dimensions.");
            return;
        }
        if health <= 0.0 && self.health > 0.0 && self.toggle_on_death.get() {
            self.health = health;
            m.queue_toggle();
            m.info(host, "Toggled off because you died.");
            return;
        }
        if health < self.health && self.toggle_on_damage.get() {
            self.health = health;
            m.queue_toggle();
            m.info(host, "Toggled off because you took damage.");
            return;
        }
        self.health = health;

        let forward = horizontal(self.yaw);
        let right = horizontal(self.yaw + 90.0);
        let mut vel = [0.0f64; 3];

        if self.rotate.get() {
            // Rotations.rotate towards what the crosshair is on
            let target = match host.crosshair_target() {
                // `getYaw(blockPosition)` aims at the middle of the block
                Some(mod_api::CrosshairTarget::Entity { entity, .. }) => entity.position(host).map(|p| p.map(|c| c.floor() + 0.5)),
                Some(mod_api::CrosshairTarget::Block { hit, .. }) => Some(hit.point),
                _ => None,
            };
            if let (Some(t), Some(eye)) = (target, crate::utils::me(host).and_then(|e| e.eye_position(host))) {
                let d = [0, 1, 2].map(|i| t[i] - eye[i]);
                let yaw = (d[2].atan2(d[0]).to_degrees() - 90.0) as f32;
                let pitch = (-d[1].atan2((d[0] * d[0] + d[2] * d[2]).sqrt()).to_degrees()) as f32;
                crate::rotations::rotate(f64::from(yaw), f64::from(pitch.clamp(-90.0, 90.0)), 0);
            }
        }

        let s = if self.keys.sprint { 1.0 } else { 0.5 };
        let step = s * self.speed_value.get();
        let k = &self.keys;
        let mut a = false;
        if k.forward {
            vel[0] += forward[0] * step;
            vel[2] += forward[1] * step;
            a = true;
        }
        if k.backward {
            vel[0] -= forward[0] * step;
            vel[2] -= forward[1] * step;
            a = true;
        }
        let mut b = false;
        if k.right {
            vel[0] += right[0] * step;
            vel[2] += right[1] * step;
            b = true;
        }
        if k.left {
            vel[0] -= right[0] * step;
            vel[2] -= right[1] * step;
            b = true;
        }
        if a && b {
            let diagonal = 1.0 / 2f64.sqrt();
            vel[0] *= diagonal;
            vel[2] *= diagonal;
        }
        if k.up {
            vel[1] += step;
        }
        if k.down {
            vel[1] -= step;
        }
        self.prev_pos = self.pos;
        self.pos = [0, 1, 2].map(|i| self.pos[i] + vel[i]);
        self.publish();
    }

    fn movement_input(&mut self, _: &Module, host: &dyn ClientHost, event: &mut MovementInputEvent) {
        let screen = screen_takes_keys(host);
        let raw = [event.forward_key, event.backward_key, event.right_key, event.left_key, event.jump, event.sneak];
        let k = &self.keys;
        let before = [k.forward, k.backward, k.right, k.left, k.up, k.down];
        if screen {
            self.held = before;
        }
        let now: [bool; 6] = std::array::from_fn(|i| {
            self.held[i] &= screen || !raw[i];
            raw[i] && !screen || self.held[i]
        });
        let [forward, backward, right, left, up, down] = now;
        self.keys = Keys { forward, backward, right, left, up, down, sprint: event.sprint };
        let sneaking = *self.sneaking.get_or_insert(event.sneak);
        event.forward = 0.0;
        event.strafe = 0.0;
        event.jump = false;
        event.sneak = self.stay_sneaking.get() && sneaking && !host.local_is_flying();
        event.forward_key = false;
        event.backward_key = false;
        event.left_key = false;
        event.right_key = false;
        event.sprint = false;
    }

    fn player_turn(&mut self, _: &Module, xo: f64, yo: f64) -> bool {
        (self.last_yaw, self.last_pitch) = (self.yaw, self.pitch);
        self.yaw += (xo * 0.15) as f32;
        self.pitch = (self.pitch + (yo * 0.15) as f32).clamp(-90.0, 90.0);
        self.publish();
        true
    }

    fn camera_pose(&mut self, _: &Module, partial: f32, position: &mut [f64; 3], yaw: &mut f32, pitch: &mut f32) {
        let t = partial as f64;
        *position = [0, 1, 2].map(|i| self.prev_pos[i] + (self.pos[i] - self.prev_pos[i]) * t);
        *yaw = self.last_yaw + (self.yaw - self.last_yaw) * partial;
        *pitch = self.last_pitch + (self.pitch - self.last_pitch) * partial;
        POSE.set(Some((*yaw, *pitch)));
        // ComeCommandMixin
        pathing::set_freecam(Some(*position));
    }

    fn camera_detached(&mut self, _: &Module) -> bool {
        true
    }

    fn render_hand(&mut self, _: &Module) -> bool {
        !self.render_hands.get()
    }

    fn mouse_scrolling(&mut self, _: &Module, host: &dyn ClientHost, scroll: f64) -> bool {
        let sensitivity = self.speed_scroll_sensitivity.get();
        if sensitivity <= 0.0 || crate::screen_id(host).is_some() {
            return false;
        }
        let speed = self.speed_value.get();
        self.speed_value.set((speed + scroll * 0.25 * (sensitivity * speed)).max(0.1));
        true
    }

    fn fov_modifier(&mut self, _: &Module, modifier: &mut f32) {
        // `fovEffectScale` 0
        if self.static_view.get() {
            *modifier = 1.0;
        }
    }

    fn game_left(&mut self, m: &Module, _: &mut dyn ClientHost) {
        if self.toggle_on_log.get() {
            m.queue_toggle();
        }
    }
}
