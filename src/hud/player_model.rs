//! `systems.hud.elements.PlayerModelHud`.
use super::renderer::{GRAY, HudRenderer};
use crate::settings::{Setting, SettingColor, Settings, boolean, color, double, int};
use crate::systems::hud::{Behaviour, Info, Late, Place};
use std::rc::Rc;

crate::meteor_enum!(
    pub enum CenterOrientation { North => "North", South => "South" }
);
struct Set {
    copy_yaw: Setting<bool>,
    custom_yaw: Setting<i32>,
    copy_pitch: Setting<bool>,
    custom_pitch: Setting<i32>,
    center_orientation: Setting<CenterOrientation>,
    custom_scale: Setting<bool>,
    scale: Setting<f64>,
    background: Setting<bool>,
    background_color: Setting<SettingColor>,
}

fn set(settings: &Settings, calc: &Late) -> Set {
    let g_general = settings.default_group();
    let g_scale = settings.group("Scale");
    let g_background = settings.group("Background");
    let copy_yaw = g_general.add(boolean("copy-yaw", "Makes the player model's yaw equal to yours.", true));
    let custom_yaw = g_general.add(int("custom-yaw", "Custom yaw for when copy yaw is off.", 0).range(-180, 180).slider(-180, 180).visible({ let copy_yaw = copy_yaw.clone(); move || !copy_yaw.get() }));
    let copy_pitch = g_general.add(boolean("copy-pitch", "Makes the player model's pitch equal to yours.", true));
    let custom_pitch = g_general.add(int("custom-pitch", "Custom pitch for when copy pitch is off.", 0).range(-90, 90).slider(-90, 90).visible({ let copy_pitch = copy_pitch.clone(); move || !copy_pitch.get() }));
    let center_orientation = g_general.add(CenterOrientation::setting("center-orientation", "Which direction the player faces when the HUD model faces directly forward.", CenterOrientation::South));
    let custom_scale = g_scale.add(boolean("custom-scale", "Applies a custom scale to this hud element.", false).on_changed({ let calc = calc.clone(); move |_| calc.call() }));
    let scale = g_scale.add(double("scale", "Custom scale.", 2.0).visible({ let custom_scale = custom_scale.clone(); move || custom_scale.get() }).min(0.5).slider(0.5, 3).on_changed({ let calc = calc.clone(); move |_| calc.call() }));
    let background = g_background.add(boolean("background", "Displays background.", false));
    let background_color = g_background.add(color("background-color", "Color used for the background.", SettingColor::rgba(25, 25, 25, 50)).visible({ let background = background.clone(); move || background.get() }));
    Set { copy_yaw, custom_yaw, copy_pitch, custom_pitch, center_orientation, custom_scale, scale, background, background_color }
}

struct PlayerModel {
    set: Set,
    place: Rc<Place>,
}

impl Behaviour for PlayerModel {
    fn render(&mut self, r: &mut HudRenderer) {
        let [x, y, w, h] = self.place.rect();
        let player = crate::utils::player_entity(r.host);
        if let Some(e) = player {
            let offset = if self.set.center_orientation.get() == CenterOrientation::North { 180.0 } else { 0.0 };
            let now = r.host.local_rotation().unwrap_or_default();
            let old = e.previous_rotation(r.host).unwrap_or(now);
            let yaw = if self.set.copy_yaw.get() {
                crate::interact::wrap_degrees(old[0] + (now[0] - old[0]) * r.partial + offset)
            } else {
                self.set.custom_yaw.get() as f32
            };
            let pitch = if self.set.copy_pitch.get() { now[1] } else { self.set.custom_pitch.get() as f32 };
            r.post(move |r| r.entity(e, x as i32, y as i32, w as i32, h as i32, -yaw, -pitch));
        }
        if self.set.background.get() {
            r.quad(x, y, w, h, self.set.background_color.get());
        } else if player.is_none() {
            r.quad(x, y, w, h, self.set.background_color.get());
            r.line(x, y, x + w, y + h, GRAY);
            r.line(x + w, y, x, y + h, GRAY);
        }
    }
}

fn create(settings: &Settings, place: &Rc<Place>) -> Box<dyn Behaviour> {
    let calc = Late::default();
    let set = set(settings, &calc);
    super::sized(&calc, place, &set.custom_scale, &set.scale, || [50.0, 75.0]);
    Box::new(PlayerModel { set, place: place.clone() })
}

pub fn info() -> Info {
    Info::new("player-model", "Displays a model of your player.", create)
}
