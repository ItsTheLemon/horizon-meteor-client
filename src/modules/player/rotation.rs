//! `systems.modules.player.Rotation`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::player_ops;
use crate::settings::{Setting, Settings, double};
use mod_api::ClientHost;

crate::meteor_enum!(
    enum LockMode { Smart => "Smart", Simple => "Simple", None => "None" }
);

struct Rotation {
    yaw_lock_mode: Setting<LockMode>,
    yaw_angle: Setting<f64>,
    pitch_lock_mode: Setting<LockMode>,
    pitch_angle: Setting<f64>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "rotation", "Changes/locks your yaw and pitch."),
        Rotation::new,
    );
}

/// Java's `Math.round(float)`.
fn round(v: f32) -> f32 {
    (f64::from(v) + 0.5).floor() as f32
}

impl Rotation {
    fn new(settings: &Settings) -> Self {
        let y = settings.group("Yaw");
        let p = settings.group("Pitch");
        let yaw_lock_mode =
            y.add(LockMode::setting("yaw-lock-mode", "The way in which your yaw is locked.", LockMode::Simple));
        let mode = yaw_lock_mode.clone();
        let yaw_angle = y.add(
            double("yaw-angle", "Yaw angle in degrees.", 0.0)
                .slider_max(360)
                .max(360)
                .visible(move || mode.get() == LockMode::Simple),
        );
        let pitch_lock_mode =
            p.add(LockMode::setting("pitch-lock-mode", "The way in which your pitch is locked.", LockMode::Simple));
        let mode = pitch_lock_mode.clone();
        let pitch_angle = p.add(
            double("pitch-angle", "Pitch angle in degrees.", 0.0)
                .range(-90, 90)
                .slider(-90, 90)
                .visible(move || mode.get() == LockMode::Simple),
        );
        Rotation { yaw_lock_mode, yaw_angle, pitch_lock_mode, pitch_angle }
    }
}

impl Behaviour for Rotation {
    fn on_activate(&mut self, m: &Module, host: &mut dyn ClientHost) {
        self.tick_post(m, host);
    }

    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let Some([yaw, pitch]) = host.local_rotation() else { return };
        let new_yaw = match self.yaw_lock_mode.get() {
            LockMode::Simple => Some(self.yaw_angle.get() as f32),
            LockMode::Smart => Some(round((yaw + 1.0) / 45.0) * 45.0),
            LockMode::None => None,
        };
        let new_pitch = match self.pitch_lock_mode.get() {
            LockMode::Simple => self.pitch_angle.get() as f32,
            LockMode::Smart => round((pitch + 1.0) / 30.0) * 30.0,
            LockMode::None => pitch,
        };
        let _ = host.set_local_rotation(new_yaw.unwrap_or(yaw), new_pitch);
        if let Some(yaw) = new_yaw {
            player_ops::set_body_yaw(yaw);
        }
    }
}
