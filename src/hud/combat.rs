//! `systems.hud.elements.CombatHud`.
use super::renderer::{GRAY, HudRenderer};
use super::text::section_color;
use crate::gui::font::Writer;
use crate::renderer::Color;
use crate::settings::{ListOf, Setting, SettingColor, Settings, boolean, color, double, list};
use crate::systems::hud::{self, Behaviour, Info, Late, Place, in_editor};
use crate::utils::{self, SortPriority};
use crate::{inv, mobs};
use mod_api::{ClientHost, EntityRef, EquipmentSlot, GameMode, ItemStack};
use std::rc::Rc;

const GREEN: Color = Color::new(15, 255, 15);
const RED: Color = Color::new(255, 15, 15);
const BLACK: Color = Color::new(0, 0, 0);

/// `EnchantmentListSetting`'s vanilla defaults.
const ENCHANTMENTS: [&str; 43] = [
    "minecraft:protection", "minecraft:fire_protection", "minecraft:feather_falling",
    "minecraft:blast_protection", "minecraft:projectile_protection", "minecraft:respiration",
    "minecraft:aqua_affinity", "minecraft:thorns", "minecraft:depth_strider", "minecraft:frost_walker",
    "minecraft:binding_curse", "minecraft:soul_speed", "minecraft:swift_sneak", "minecraft:sharpness",
    "minecraft:smite", "minecraft:bane_of_arthropods", "minecraft:knockback", "minecraft:fire_aspect",
    "minecraft:looting", "minecraft:sweeping_edge", "minecraft:efficiency", "minecraft:silk_touch",
    "minecraft:unbreaking", "minecraft:fortune", "minecraft:power", "minecraft:punch", "minecraft:flame",
    "minecraft:infinity", "minecraft:luck_of_the_sea", "minecraft:lure", "minecraft:loyalty",
    "minecraft:impaling", "minecraft:riptide", "minecraft:channeling", "minecraft:multishot",
    "minecraft:quick_charge", "minecraft:piercing", "minecraft:density", "minecraft:breach",
    "minecraft:wind_burst", "minecraft:lunge", "minecraft:mending", "minecraft:vanishing_curse",
];

/// `getItem(0..=5)`, with what the editor shows.
const ITEMS: [(EquipmentSlot, &str); 6] = [
    (EquipmentSlot::Feet, "minecraft:netherite_boots"),
    (EquipmentSlot::Legs, "minecraft:netherite_leggings"),
    (EquipmentSlot::Chest, "minecraft:netherite_chestplate"),
    (EquipmentSlot::Head, "minecraft:netherite_helmet"),
    (EquipmentSlot::OffHand, "minecraft:totem_of_undying"),
    (EquipmentSlot::MainHand, "minecraft:end_crystal"),
];

struct Set {
    displayed_enchantments: Setting<Vec<String>>,
    range: Setting<f64>,
    health_color1: Setting<SettingColor>,
    health_color2: Setting<SettingColor>,
    health_color3: Setting<SettingColor>,
    enchantment_text_color: Setting<SettingColor>,
    display_ping: Setting<bool>,
    ping_color1: Setting<SettingColor>,
    ping_color2: Setting<SettingColor>,
    ping_color3: Setting<SettingColor>,
    display_distance: Setting<bool>,
    dist_color1: Setting<SettingColor>,
    dist_color2: Setting<SettingColor>,
    dist_color3: Setting<SettingColor>,
    custom_scale: Setting<bool>,
    scale: Setting<f64>,
    background: Setting<bool>,
    background_color: Setting<SettingColor>,
}

fn set(settings: &Settings, calc: &Late) -> Set {
    let g_general = settings.default_group();
    let g_enchantments = settings.group("Enchantments");
    let g_health = settings.group("Health");
    let g_distance = settings.group("Distance");
    let g_ping = settings.group("Ping");
    let g_scale = settings.group("Scale");
    let g_background = settings.group("Background");
    let range = g_general.add(double("range", "The range to target players.", 100.0).min(1).slider_max(200));
    let displayed_enchantments = g_enchantments.add(list(
        ListOf::Enchantment,
        "displayed-enchantments",
        "The enchantments that are shown on nametags.",
        &ENCHANTMENTS,
    ));
    let health_color1 = g_health.add(color("health-stage-1", "The color on the left of the health gradient.", SettingColor::new(255, 15, 15)));
    let health_color2 = g_health.add(color("health-stage-2", "The color in the middle of the health gradient.", SettingColor::new(255, 150, 15)));
    let health_color3 = g_health.add(color("health-stage-3", "The color on the right of the health gradient.", SettingColor::new(15, 255, 15)));
    let enchantment_text_color = g_enchantments.add(color("enchantment-color", "Color of enchantment text.", SettingColor::new(255, 255, 255)));
    let display_ping = g_ping.add(boolean("ping", "Shows the player's ping.", true));
    let ping_color1 = g_ping.add(color("ping-stage-1", "Color of ping text when under 75.", SettingColor::new(15, 255, 15)).visible({ let display_ping = display_ping.clone(); move || display_ping.get() }));
    let ping_color2 = g_ping.add(color("ping-stage-2", "Color of ping text when between 75 and 200.", SettingColor::new(255, 150, 15)).visible({ let display_ping = display_ping.clone(); move || display_ping.get() }));
    let ping_color3 = g_ping.add(color("ping-stage-3", "Color of ping text when over 200.", SettingColor::new(255, 15, 15)).visible({ let display_ping = display_ping.clone(); move || display_ping.get() }));
    let display_distance = g_distance.add(boolean("distance", "Shows the distance between you and the player.", true));
    let dist_color1 = g_distance.add(color("distance-stage-1", "The color when a player is within 10 blocks of you.", SettingColor::new(255, 15, 15)).visible({ let display_distance = display_distance.clone(); move || display_distance.get() }));
    let dist_color2 = g_distance.add(color("distance-stage-2", "The color when a player is within 50 blocks of you.", SettingColor::new(255, 150, 15)).visible({ let display_distance = display_distance.clone(); move || display_distance.get() }));
    let dist_color3 = g_distance.add(color("distance-stage-3", "The color when a player is greater then 50 blocks away from you.", SettingColor::new(15, 255, 15)).visible({ let display_distance = display_distance.clone(); move || display_distance.get() }));
    let custom_scale = g_scale.add(boolean("custom-scale", "Applies a custom scale to this hud element.", false).on_changed({ let calc = calc.clone(); move |_| calc.call() }));
    let scale = g_scale.add(double("scale", "Custom scale.", 2.0).visible({ let custom_scale = custom_scale.clone(); move || custom_scale.get() }).min(0.5).slider(0.5, 3).on_changed({ let calc = calc.clone(); move |_| calc.call() }));
    let background = g_background.add(boolean("background", "Displays background.", false));
    let background_color = g_background.add(color("background-color", "Color used for the background.", SettingColor::rgba(25, 25, 25, 50)).visible({ let background = background.clone(); move || background.get() }));
    Set { displayed_enchantments, range, health_color1, health_color2, health_color3, enchantment_text_color, display_ping, ping_color1, ping_color2, ping_color3, display_distance, dist_color1, dist_color2, dist_color3, custom_scale, scale, background, background_color }
}

struct Combat {
    set: Rc<Set>,
    place: Rc<Place>,
}

/// `TargetUtils.getPlayerTarget`.
fn player_target(host: &dyn ClientHost, range: f64) -> Option<EntityRef> {
    let good = |e: EntityRef| {
        utils::kind(host, e) == "minecraft:player"
            && mobs::health(host, e).is_none_or(|h| h > 0.0)
            && utils::is_within(host, e, range)
            && !utils::is_friend(host, e)
            && match crate::fakes::get(e.id()) {
                Some(fake) => !fake.no_hit,
                None => tab_entry(host, e).is_some_and(|t| t.0 == GameMode::Survival),
            }
    };
    utils::target(host, &good, SortPriority::LowestDistance)
}

fn tab_entry(host: &dyn ClientHost, e: EntityRef) -> Option<(GameMode, i32)> {
    crate::modules::render::nametags::tab_entry(host, &e.name(host)?)
}

fn friend_state(host: &dyn ClientHost, e: EntityRef, items: &[Option<ItemStack>; 6], primary: Color) -> (&'static str, Color) {
    if utils::is_friend(host, e) {
        return ("Friend", crate::systems::config::get().friend_color.get());
    }
    if items[..4].iter().all(Option::is_none) {
        return ("Naked", GREEN);
    }
    let threat = items.iter().flatten().any(|s| {
        let id = inv::id_of(host, s.item()).unwrap_or_default();
        let name = id.strip_prefix("minecraft:").unwrap_or(&id);
        name.ends_with("_sword") || name.ends_with("_bed") || name == "end_crystal" || name == "respawn_anchor"
    });
    if threat { ("Threat", RED) } else { ("Unknown", primary) }
}

impl Set {
    fn scale(&self) -> f64 {
        if self.custom_scale.get() { self.scale.get() } else { hud::get().text_scale.get() }
    }
    fn draw(&self, r: &mut HudRenderer, [left, top, w, h]: [f64; 4]) {
        let (host, s, editor) = (r.host, self.scale(), in_editor());
        let (mut x, mut y) = (left, top);
        let (primary, secondary) = (section_color(0), section_color(1));
        let target = if editor { utils::player_entity(host) } else { player_target(host, self.range.get()) };
        if target.is_none() && !editor {
            return;
        }
        if self.background.get() {
            r.color_begin();
            r.quad(x, y, w, h, self.background_color.get());
        }
        let Some(e) = target else {
            r.line(x, y, x + w, y + h, GRAY);
            r.line(x + w, y, x, y + h, GRAY);
            return r.color_render(1.0);
        };
        r.color_render(1.0);
        let now = e.rotation(host).unwrap_or_default();
        let old = e.previous_rotation(host).unwrap_or(now);
        let yaw = crate::interact::wrap_degrees(old[0] + (now[0] - old[0]) * r.partial);
        let at = [x + 5.0 * s, y + 10.0 * s, 50.0 * s, 60.0 * s].map(|v| v as i32);
        r.entity(e, at[0], at[1], at[2], at[3], -yaw, -now[1]);

        x += 50.0 * s;
        y += 5.0 * s;
        let name = e.name(host).unwrap_or_default();
        let name_color = utils::player_color(host, e, primary);
        let ping = tab_entry(host, e).map_or(0, |t| t.1);
        let stage = |value: f64, low: f64, high: f64, c: [&Setting<Color>; 3]| {
            c[if value <= low { 0 } else if value <= high { 1 } else { 2 }].get()
        };
        let ping_color = stage(ping as f64, 75.0, 200.0, [&self.ping_color1, &self.ping_color2, &self.ping_color3]);
        let mut dist = 0.0;
        if let (false, Some(a), Some(b)) =
            (editor, utils::player_entity(host).and_then(|m| m.position(host)), e.position(host))
        {
            let d = utils::squared_distance(a, b).sqrt() as f32;
            dist = crate::starscript::java_round(d as f64 * 100.0) as f64 / 100.0;
        }
        let dist_color = stage(dist, 10.0, 50.0, [&self.dist_color1, &self.dist_color2, &self.dist_color3]);
        let items = ITEMS.map(|(slot, shown)| {
            if editor { super::display(host, shown) } else { mobs::equipment(host, e, slot) }
        });
        let (friend, friend_color) = friend_state(host, e, &items, primary);

        let t = Writer::begin_big(0.45 * s);
        let width = |text: &str| t.width(text, false);
        r.write(&t, &name, x, y, name_color, false);
        y += t.height(false);
        r.write(&t, friend, x, y, friend_color, false);
        let mut at = x + width(friend);
        let ping = (self.display_ping.get(), format!("{ping}ms"), ping_color);
        let far = (self.display_distance.get(), crate::starscript::double_to_string(dist) + "m", dist_color);
        for (_, text, color) in [ping, far].iter().filter(|p| p.0) {
            r.write(&t, " | ", at, y, secondary, false);
            r.write(&t, text, at + width(" | "), y, *color, false);
            at += width(" | ") + width(text);
        }
        y += 10.0 * s;

        let by = s as f32 as f64;
        let t = Writer::begin_big(0.35);
        for (position, stack) in items.iter().rev().enumerate() {
            let position = position as f64;
            let Some(stack) = stack else { continue };
            r.item(Some(stack), (x + position * 20.0 * s) as i32, y as i32, s as f32, true, None);
            let mut line_y = y / s + 18.0;
            for (id, level) in crate::modules::render::nametags::enchantments(stack) {
                if !self.displayed_enchantments.with(|d| d.contains(&id)) {
                    continue;
                }
                let name: String = utils::names::enchantment(host, &id).chars().take(3).collect();
                let name = format!("{name} {level}");
                let line_x = x / s + position * 20.0 + 8.0 - t.width(&name, false) / 2.0;
                let color = if id.ends_with("_curse") { RED } else { self.enchantment_text_color.get() };
                r.scaled_write(by, |r| {
                    r.write(&t, &name, line_x, line_y, color, false);
                });
                line_y += t.height(false);
            }
        }

        let (x, y) = (left / s + 5.0, (top + 75.0 * s) as i32 as f64 / s + 5.0);
        r.color_begin();
        r.box_lines(x, y, 165.0, 11.0, BLACK);
        r.color_render(by);
        let (x, y) = (x + 2.0, y + 2.0);
        let max = mobs::max_health(host, e).unwrap_or(20.0);
        let total = (max + 16.0) as i32;
        let whole = [(161.0 * max / total as f32) as i32, 161 * 16 / total.max(1)];
        let part = [(mobs::health(host, e).unwrap_or(0.0) / max) as f64, (mobs::absorption(host, e) / 16.0) as f64];
        let [health, absorb] = [0, 1].map(|i| (whole[i] as f64 * part[i]) as i32 as f64);
        let [c1, c2, c3] = [&self.health_color1, &self.health_color2, &self.health_color3].map(|c| c.get());
        r.color_begin();
        r.quad4(x, y, health, 7.0, [c1, c2, c2, c1]);
        r.quad4(x + health, y, absorb, 7.0, [c2, c3, c3, c2]);
        r.color_render(by);
    }
}

impl Behaviour for Combat {
    fn render(&mut self, r: &mut HudRenderer) {
        let (set, rect) = (self.set.clone(), self.place.rect());
        r.post(move |r| set.draw(r, rect));
    }
}

fn create(settings: &Settings, place: &Rc<Place>) -> Box<dyn Behaviour> {
    let calc = Late::default();
    let set = Rc::new(set(settings, &calc));
    let (weak, at) = (Rc::downgrade(&set), place.clone());
    calc.set(move || {
        let s = weak.upgrade().map_or(1.0, |s| s.scale());
        at.set_size(175.0 * s, 95.0 * s);
    });
    calc.call();
    Box::new(Combat { set, place: place.clone() })
}

pub fn info() -> Info {
    Info::new("combat", "Displays information about your combat target.", create)
}
