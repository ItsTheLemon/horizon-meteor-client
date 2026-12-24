//! `systems.modules.render.FreeLook`. `mixin/render/free_look_camera.rs` gives the camera these
//! angles before it moves back from the player.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, double};
use mod_api::{CameraType, ClientHost};

thread_local! {
    static CAMERA: std::cell::Cell<Option<(f32, f32)>> = const { std::cell::Cell::new(None) };
}

/// The camera's own yaw and pitch while the module is on.
pub fn camera() -> Option<(f32, f32)> {
    CAMERA.get()
}

crate::meteor_enum!(
    enum Mode { Player => "Player", Camera => "Camera" }
);

struct FreeLook {
    mode: Setting<Mode>,
    toggle_perspective: Setting<bool>,
    sensitivity: Setting<f64>,
    arrows: Setting<bool>,
    arrow_speed: Setting<f64>,
    before: Option<CameraType>,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Render, "free-look", "Allows more rotation options in third person."), FreeLook::new);
}

impl FreeLook {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let a = settings.group("Arrows");
        FreeLook {
            mode: g.add(Mode::setting("mode", "Which entity to rotate.", Mode::Player)),
            toggle_perspective: g.add(boolean("toggle-perspective", "Changes your perspective on toggle.", true)),
            sensitivity: g.add(double("camera-sensitivity", "How fast the camera moves in camera mode.", 8.0).min(0).slider_max(10)),
            arrows: a.add(boolean(
                "arrows-control-opposite",
                "Allows you to control the other entities rotation with the arrow keys.",
                true,
            )),
            arrow_speed: a.add(double("arrow-speed", "Rotation speed with arrow keys.", 4.0).min(0)),
            before: None,
        }
    }
}

impl Behaviour for FreeLook {
    fn on_activate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if let Some([yaw, pitch]) = host.local_rotation() {
            CAMERA.set(Some((yaw, pitch)));
        }
        let before = host.camera_type();
        self.before = Some(before);
        if before != CameraType::ThirdPersonBack && self.toggle_perspective.get() {
            host.set_camera_type(CameraType::ThirdPersonBack);
        }
    }

    fn on_deactivate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        CAMERA.set(None);
        if let Some(before) = self.before
            && host.camera_type() != before
            && self.toggle_perspective.get()
        {
            host.set_camera_type(before);
        }
    }

    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let Some((mut yaw, mut pitch)) = CAMERA.get() else { return };
        let Some([mut player_yaw, mut player_pitch]) = host.local_rotation() else { return };
        if self.arrows.get() {
            let down = |k: &str| crate::utils::key_down(&format!("key.keyboard.{k}"));
            let mut i = 0.0;
            while i < self.arrow_speed.get() * 2.0 {
                i += 1.0;
                let (y, p) = match self.mode.get() {
                    Mode::Player => (&mut yaw, &mut pitch),
                    Mode::Camera => (&mut player_yaw, &mut player_pitch),
                };
                if down("left") {
                    *y -= 0.5;
                }
                if down("right") {
                    *y += 0.5;
                }
                if down("up") {
                    *p -= 0.5;
                }
                if down("down") {
                    *p += 0.5;
                }
            }
        }
        if self.mode.get() == Mode::Camera {
            let _ = host.set_local_rotation(player_yaw, player_pitch.clamp(-90.0, 90.0));
        }
        pitch = pitch.clamp(-90.0, 90.0);
        CAMERA.set(Some((yaw, pitch)));
    }

    fn player_turn(&mut self, _: &Module, xo: f64, yo: f64) -> bool {
        if self.mode.get() != Mode::Camera {
            return false;
        }
        let Some((yaw, pitch)) = CAMERA.get() else { return false };
        let s = self.sensitivity.get() as f32;
        CAMERA.set(Some((yaw + xo as f32 / s, (pitch + yo as f32 / s).clamp(-90.0, 90.0))));
        true
    }
}
