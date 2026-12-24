//! `systems.hud.elements.PlayerRadarHud`.
use super::renderer::HudRenderer;
use crate::settings::{Setting, SettingColor, Settings, boolean, color, double, int};
use crate::systems::hud::{self, Alignment, Behaviour, Info, Place};
use crate::utils;
use mod_api::EntityRef;
use std::rc::Rc;

struct Set {
    limit: Setting<i32>,
    distance: Setting<bool>,
    friends: Setting<bool>,
    shadow: Setting<bool>,
    primary_color: Setting<SettingColor>,
    secondary_color: Setting<SettingColor>,
    alignment: Setting<Alignment>,
    border: Setting<i32>,
    custom_scale: Setting<bool>,
    scale: Setting<f64>,
    background: Setting<bool>,
    background_color: Setting<SettingColor>,
}

fn set(settings: &Settings) -> Set {
    let g_general = settings.default_group();
    let g_scale = settings.group("Scale");
    let g_background = settings.group("Background");
    let limit = g_general.add(int("limit", "The max number of players to show.", 10).min(1).slider(1, 20));
    let distance = g_general.add(boolean("distance", "Shows the distance to the player next to their name.", false));
    let friends = g_general.add(boolean("display-friends", "Whether to show friends or not.", true));
    let shadow = g_general.add(boolean("shadow", "Renders shadow behind text.", true));
    let primary_color = g_general.add(color("primary-color", "Primary color.", SettingColor::new(255, 255, 255)));
    let secondary_color = g_general.add(color("secondary-color", "Secondary color.", SettingColor::new(175, 175, 175)));
    let alignment = g_general.add(Alignment::setting("alignment", "Horizontal alignment.", Alignment::Auto));
    let border = g_general.add(int("border", "How much space to add around the element.", 0));
    let custom_scale = g_scale.add(boolean("custom-scale", "Applies a custom scale to this hud element.", false));
    let scale = g_scale.add(double("scale", "Custom scale.", 1.0).visible({ let custom_scale = custom_scale.clone(); move || custom_scale.get() }).min(0.5).slider(0.5, 3));
    let background = g_background.add(boolean("background", "Displays background.", false));
    let background_color = g_background.add(color("background-color", "Color used for the background.", SettingColor::rgba(25, 25, 25, 50)).visible({ let background = background.clone(); move || background.get() }));
    Set { limit, distance, friends, shadow, primary_color, secondary_color, alignment, border, custom_scale, scale, background, background_color }
}

struct PlayerRadar {
    set: Set,
    place: Rc<Place>,
}

impl PlayerRadar {
    fn scale(&self) -> f64 {
        if self.set.custom_scale.get() { self.set.scale.get() } else { hud::get().text_scale.get() }
    }
    fn set_size(&self, width: f64, height: f64) {
        let border = self.set.border.get() as f64 * 2.0;
        self.place.set_size(width + border, height + border);
    }
    fn align_x(&self, width: f64) -> f64 {
        let own = self.place.width() - self.set.border.get() * 2;
        self.place.align_x(own as f64, width, self.set.alignment.get())
    }
    /// The players to list with their distance to the camera's entity.
    fn players(&self, r: &HudRenderer) -> Option<Vec<(EntityRef, String, f32)>> {
        let host = r.host;
        let me = utils::player_entity(host)?;
        let camera = host.camera_entity().unwrap_or(me);
        let from = camera.position(host)?;
        let mut players: Vec<EntityRef> =
            utils::entities(host).into_iter().filter(|e| utils::kind(host, *e) == "minecraft:player").collect();
        // all but the last of those past the limit go, before they are sorted
        let (limit, len) = (self.set.limit.get().max(1) as usize, players.len());
        if len > limit {
            players.drain(limit - 1..len - 1);
        }
        let mut list: Vec<_> = players
            .into_iter()
            .filter_map(|e| Some((e, utils::squared_distance(e.position(host)?, from))))
            .collect();
        list.sort_by(|a, b| a.1.total_cmp(&b.1));
        let friends = self.set.friends.get();
        let kept = list.into_iter().filter(|(e, _)| *e != me && (friends || !utils::is_friend(host, *e)));
        Some(kept.map(|(e, d)| (e, e.name(host).unwrap_or_default(), d.sqrt() as f32)).collect())
    }
}

fn meters(distance: f32) -> String {
    format!("({}m)", crate::starscript::java_round(distance as f64))
}

impl Behaviour for PlayerRadar {
    fn tick(&mut self, r: &HudRenderer) {
        let (shadow, scale) = (self.set.shadow.get(), self.scale());
        let mut width = r.text_width("Players:", shadow, scale);
        let mut height = r.text_height(shadow, scale);
        for (_, mut text, distance) in self.players(r).unwrap_or_default() {
            if self.set.distance.get() {
                text += &meters(distance);
            }
            width = width.max(r.text_width(&text, shadow, scale));
            height += r.text_height(shadow, scale) + 2.0;
        }
        self.set_size(width, height);
    }
    fn render(&mut self, r: &mut HudRenderer) {
        let [left, top, w, h] = self.place.rect();
        let (shadow, scale, border) = (self.set.shadow.get(), self.scale(), self.set.border.get() as f64);
        let mut y = top + border;
        if self.set.background.get() {
            r.quad(left, top, w, h, self.set.background_color.get());
        }
        let secondary = self.set.secondary_color.get();
        let x = left + border + self.align_x(r.text_width("Players:", shadow, scale));
        r.text("Players:", x, y, secondary, shadow, scale);
        let space = r.text_width(" ", shadow, scale);
        for (e, text, distance) in self.players(r).unwrap_or_default() {
            let color = utils::player_color(r.host, e, self.set.primary_color.get());
            let far = self.set.distance.get().then(|| meters(distance));
            let mut width = r.text_width(&text, shadow, scale);
            if let Some(far) = &far {
                width += space + r.text_width(far, shadow, scale);
            }
            let x = left + border + self.align_x(width);
            y += r.text_height(shadow, scale) + 2.0;
            // the name keeps the HUD's own scale, as in Java
            let x = r.text(&text, x, y, color, shadow, r.default_scale());
            if let Some(far) = &far {
                r.text(far, x + space, y, secondary, shadow, scale);
            }
        }
    }
}

fn create(settings: &Settings, place: &Rc<Place>) -> Box<dyn Behaviour> {
    Box::new(PlayerRadar { set: set(settings), place: place.clone() })
}

pub fn info() -> Info {
    Info::new("player-radar", "Displays players in your visual range.", create)
}
