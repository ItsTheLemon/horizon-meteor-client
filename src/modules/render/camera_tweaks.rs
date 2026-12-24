//! `systems.modules.render.CameraTweaks`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Keybind, Setting, Settings, boolean, double, keybind};
use mod_api::{CameraType, ClientHost};

thread_local! {
    static CLIP: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
}

/// The distance to put the third-person camera at without clipping it, when `clip` is on.
pub fn clip_distance() -> Option<f32> {
    CLIP.get()
}

struct CameraTweaks {
    clip: Setting<bool>,
    camera_distance: Setting<f64>,
    scrolling: Setting<bool>,
    bind: Setting<Keybind>,
    sensitivity: Setting<f64>,
    distance: f64,
    last_setting: f64,
    perspective: CameraType,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "camera-tweaks", "Allows modification of the third person camera."),
        CameraTweaks::new,
    );
}

impl CameraTweaks {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let s = settings.group("Scrolling");
        let clip = g.add(boolean("clip", "Allows the camera to clip through blocks.", true));
        let camera_distance =
            g.add(double("camera-distance", "The distance the third person camera is from the player.", 4.0).min(0));
        let scrolling = s.add(boolean("scrolling", "Allows you to scroll to change camera distance.", true));
        let v = scrolling.clone();
        let bind = s.add(
            keybind("bind", "Binds camera distance scrolling to a key.", Keybind::key("key.keyboard.left.alt"))
                .visible(move || v.get()),
        );
        let v = scrolling.clone();
        let sensitivity = s.add(
            double("sensitivity", "Sensitivity of the scroll wheel when changing the cameras distance.", 1.0)
                .visible(move || v.get())
                .min(0.01),
        );
        CameraTweaks {
            clip, camera_distance, scrolling, bind, sensitivity,
            distance: 4.0,
            last_setting: 4.0,
            perspective: CameraType::FirstPerson,
        }
    }

    fn reset(&mut self) {
        self.distance = self.camera_distance.get();
        self.last_setting = self.distance;
    }
}

impl Behaviour for CameraTweaks {
    fn on_activate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        self.reset();
        self.perspective = host.camera_type();
    }

    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        CLIP.set(None);
    }

    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if self.perspective != host.camera_type() || self.last_setting != self.camera_distance.get() {
            self.perspective = host.camera_type();
            self.reset();
        }
    }

    fn mouse_scrolling(&mut self, _: &Module, host: &dyn ClientHost, scroll: f64) -> bool {
        let bind = self.bind.get();
        if host.camera_type() == CameraType::FirstPerson
            || crate::screen_id(host).is_some()
            || !self.scrolling.get()
            || (bind.is_set() && !crate::utils::key_down(&bind.key))
            || self.sensitivity.get() <= 0.0
        {
            return false;
        }
        self.distance -= scroll * 0.25 * (self.sensitivity.get() * self.distance);
        true
    }

    fn camera_distance(&mut self, _: &Module, distance: &mut f32) {
        *distance = self.distance as f32;
        CLIP.set(self.clip.get().then_some(*distance));
    }
}
