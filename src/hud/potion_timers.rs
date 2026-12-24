//! `systems.hud.elements.PotionTimersHud`.
use super::renderer::{HudRenderer, WHITE};
use crate::renderer::Color;
use crate::settings::color::hsb_to_rgb;
use crate::settings::{ListOf, Setting, SettingColor, Settings, boolean, color, double, int, list};
use crate::systems::hud::{self, Alignment, Behaviour, Info, Place, in_editor};
use mod_api::{ActiveEffect, ClientHost};
use std::rc::Rc;

/// `MobEffect.getColor` of the vanilla effects, which the mod API does not give.
const COLORS: [(&str, i32); 40] = [
    ("speed", 0x33EBFF), ("slowness", 0x8BAFE0), ("haste", 0xD9C043), ("mining_fatigue", 0x4A4217),
    ("strength", 0xFFC700), ("instant_health", 0xF82423), ("instant_damage", 0xA9656A), ("jump_boost", 0xFDFF84),
    ("nausea", 0x551D4A), ("regeneration", 0xCD5CAB), ("resistance", 0x9146F0), ("fire_resistance", 0xFF9900),
    ("water_breathing", 0x98DAC0), ("invisibility", 0xF6F6F6), ("blindness", 0x1F1F23),
    ("night_vision", 0xC2FF66), ("hunger", 0x587653), ("weakness", 0x484D48), ("poison", 0x87A363),
    ("wither", 0x736156), ("health_boost", 0xF87D23), ("absorption", 0x2552A5), ("saturation", 0xF82423),
    ("glowing", 0x94A061), ("levitation", 0xCEFFFF), ("luck", 0x59C106), ("unluck", 0xC0A44D),
    ("slow_falling", 0xF3CFB9), ("conduit_power", 0x1DC2D1), ("dolphins_grace", 0x88A3BE), ("bad_omen", 0x0B6138),
    ("hero_of_the_village", 0x44FF44), ("darkness", 0x292721), ("trial_omen", 0x16A6A6), ("raid_omen", 0xDE4058),
    ("wind_charged", 0xBDC9FF), ("weaving", 0x78695A), ("oozing", 0x99FFA3), ("infested", 0x8C9B8C),
    ("breath_of_the_nautilus", 0x00FFEE),
];

crate::meteor_enum!(
    pub enum ColorMode { Effect => "Effect", Flat => "Flat", Rainbow => "Rainbow" }
);
struct Set {
    hidden_effects: Setting<Vec<String>>,
    show_ambient: Setting<bool>,
    color_mode: Setting<ColorMode>,
    flat_color: Setting<SettingColor>,
    rainbow_speed: Setting<f64>,
    rainbow_spread: Setting<f64>,
    rainbow_saturation: Setting<f64>,
    rainbow_brightness: Setting<f64>,
    shadow: Setting<bool>,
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
    let hidden_effects = g_general.add(list(ListOf::StatusEffect, "hidden-effects", "Which effects not to show in the list.", &[]));
    let show_ambient = g_general.add(boolean("show-ambient", "Whether to show ambient effects like from beacons and conduits.", true));
    let color_mode = g_general.add(ColorMode::setting("color-mode", "What color to use for effects.", ColorMode::Effect));
    let flat_color = g_general.add(color("flat-color", "Color for flat color mode.", SettingColor::new(225, 25, 25)).visible({ let color_mode = color_mode.clone(); move || color_mode.get() == ColorMode::Flat }));
    let rainbow_speed = g_general.add(double("rainbow-speed", "Rainbow speed of rainbow color mode.", 0.05).slider_min(0.01).slider_max(0.2).decimal_places(4).visible({ let color_mode = color_mode.clone(); move || color_mode.get() == ColorMode::Rainbow }));
    let rainbow_spread = g_general.add(double("rainbow-spread", "Rainbow spread of rainbow color mode.", 0.01).slider_min(0.001).slider_max(0.05).decimal_places(4).visible({ let color_mode = color_mode.clone(); move || color_mode.get() == ColorMode::Rainbow }));
    let rainbow_saturation = g_general.add(double("rainbow-saturation", "Saturation of rainbow color mode.", 1.0).slider(0.0, 1.0).visible({ let color_mode = color_mode.clone(); move || color_mode.get() == ColorMode::Rainbow }));
    let rainbow_brightness = g_general.add(double("rainbow-brightness", "Brightness of rainbow color mode.", 1.0).slider(0.0, 1.0).visible({ let color_mode = color_mode.clone(); move || color_mode.get() == ColorMode::Rainbow }));
    let shadow = g_general.add(boolean("shadow", "Renders shadow behind text.", true));
    let alignment = g_general.add(Alignment::setting("alignment", "Horizontal alignment.", Alignment::Auto));
    let border = g_general.add(int("border", "How much space to add around the element.", 0));
    let custom_scale = g_scale.add(boolean("custom-scale", "Applies a custom scale to this hud element.", false));
    let scale = g_scale.add(double("scale", "Custom scale.", 1.0).visible({ let custom_scale = custom_scale.clone(); move || custom_scale.get() }).min(0.5).slider(0.5, 3));
    let background = g_background.add(boolean("background", "Displays background.", false));
    let background_color = g_background.add(color("background-color", "Color used for the background.", SettingColor::rgba(25, 25, 25, 50)).visible({ let background = background.clone(); move || background.get() }));
    Set { hidden_effects, show_ambient, color_mode, flat_color, rainbow_speed, rainbow_spread, rainbow_saturation, rainbow_brightness, shadow, alignment, border, custom_scale, scale, background, background_color }
}

struct PotionTimers {
    set: Set,
    place: Rc<Place>,
    texts: Vec<(String, String)>,
    hue: f64,
}

/// `MobEffectUtil.formatDuration` with a factor of 1.
fn duration(host: &dyn ClientHost, ticks: i32) -> String {
    if ticks == -1 {
        return crate::utils::names::translated(host, "effect.duration.infinite");
    }
    let rate = host.tick_rate().map_or(20.0, |t| t.tick_rate);
    let seconds = (ticks as f32 / rate).floor() as i32;
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 { format!("{h:02}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

impl PotionTimers {
    fn scale(&self) -> f64 {
        if self.set.custom_scale.get() { self.set.scale.get() } else { hud::get().text_scale.get() }
    }
    fn set_size(&self, width: f64, height: f64) {
        let border = self.set.border.get() as f64 * 2.0;
        self.place.set_size(width + border, height + border);
    }
    /// The effects that are shown, by id. `None` without a player.
    fn effects(&self, host: &dyn ClientHost) -> Option<Vec<(String, ActiveEffect)>> {
        let me = crate::utils::player_entity(host)?;
        let all = host.living(me).and_then(|l| l.effects(host)).unwrap_or_default();
        let (hidden, ambient) = (self.set.hidden_effects.get(), self.set.show_ambient.get());
        let all = all.into_iter().map(|e| (mod_api::__private::effect_key_id(e.id).unwrap_or_default().to_owned(), e));
        Some(all.filter(|(id, e)| !hidden.contains(id) && (ambient || !e.ambient)).collect())
    }
    fn is_preview(&self, host: &dyn ClientHost) -> bool {
        self.effects(host).is_none_or(|e| in_editor() && e.is_empty())
    }
}

impl Behaviour for PotionTimers {
    fn tick(&mut self, r: &HudRenderer) {
        let (shadow, scale) = (self.set.shadow.get(), self.scale());
        if self.is_preview(r.host) {
            return self.set_size(r.text_width("Potion Timers 0:00", shadow, scale), r.text_height(shadow, scale));
        }
        let (mut width, mut height) = (0.0_f64, 0.0);
        self.texts.clear();
        for (id, e) in self.effects(r.host).unwrap_or_default() {
            let name = crate::utils::names::effect(r.host, &id);
            let text = format!("{name} {} ({})", e.amplifier + 1, duration(r.host, e.duration));
            width = width.max(r.text_width(&text, shadow, scale));
            height += r.text_height(shadow, scale);
            self.texts.push((id, text));
        }
        self.set_size(width, height);
    }
    fn render(&mut self, r: &mut HudRenderer) {
        let [left, top, w, h] = self.place.rect();
        let (shadow, scale, border) = (self.set.shadow.get(), self.scale(), self.set.border.get());
        let (x, mut y) = (left + border as f64, top + border as f64);
        if self.set.background.get() {
            r.quad(left, top, w, h, self.set.background_color.get());
        }
        if self.is_preview(r.host) {
            r.text("Potion Timers 0:00", x, y, WHITE, shadow, scale);
            return;
        }
        self.hue += self.set.rainbow_speed.get() * r.delta;
        if self.hue > 1.0 {
            self.hue -= 1.0;
        } else if self.hue < -1.0 {
            self.hue += 1.0;
        }
        let mut hue = self.hue;
        for (id, text) in &self.texts {
            let color = match self.set.color_mode.get() {
                ColorMode::Effect => {
                    let name = id.strip_prefix("minecraft:").unwrap_or(id);
                    let c = COLORS.iter().find(|c| c.0 == name).map_or(0xFF_FFFF, |c| c.1);
                    Color::new(c >> 16 & 255, c >> 8 & 255, c & 255)
                }
                ColorMode::Flat => self.set.flat_color.get(),
                ColorMode::Rainbow => {
                    hue += self.set.rainbow_spread.get();
                    let (s, b) = (self.set.rainbow_saturation.get(), self.set.rainbow_brightness.get());
                    let [r, g, b] = hsb_to_rgb(hue as f32, s as f32, b as f32);
                    Color::new(r, g, b)
                }
            };
            let own = (self.place.width() - border * 2) as f64;
            let at = self.place.align_x(own, r.text_width(text, shadow, scale), self.set.alignment.get());
            r.text(text, x + at, y, color, shadow, scale);
            y += r.text_height(shadow, scale);
        }
    }
}

fn create(settings: &Settings, place: &Rc<Place>) -> Box<dyn Behaviour> {
    Box::new(PotionTimers { set: set(settings), place: place.clone(), texts: Vec::new(), hue: 0.0 })
}

pub fn info() -> Info {
    Info::new("potion-timers", "Displays active potion effects with timers.", create)
}
