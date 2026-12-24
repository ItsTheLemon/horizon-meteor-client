//! `systems.modules.render.Nametags`.
use crate::gui::font::{Writer, custom};
use crate::gui::nametag;
use crate::gui::render::Renderer;
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, rgba};
use crate::settings::{ListOf, Setting, Settings, boolean, color, double, int, list};
use crate::utils;
use mod_api::{ClientHost, DrawContext, EntityRef, EquipmentSlot, GameMode, ItemStack};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

crate::meteor_enum!(
    enum Durability { None => "None", Total => "Total", Percentage => "Percentage" }
);
crate::meteor_enum!(
    enum Position { Above => "Above", OnTop => "OnTop" }
);
crate::meteor_enum!(
    enum DistanceColorMode { Gradient => "Gradient", Flat => "Flat" }
);

const WHITE: (i32, i32, i32) = (255, 255, 255);
const RED: (i32, i32, i32) = (255, 25, 25);
const AMBER: (i32, i32, i32) = (255, 105, 25);
const GREEN: (i32, i32, i32) = (25, 252, 25);
const GOLD: (i32, i32, i32) = (232, 185, 35);

fn col(c: (i32, i32, i32)) -> Color {
    rgba(c.0, c.1, c.2, 255)
}

/// An item frame as the name tag pass saw it this frame.
pub struct Frame {
    glow: bool,
    pos: [f64; 3],
    /// Item id, count and custom name.
    item: Option<(String, u32, Option<String>)>,
}

thread_local! {
    static FRAMES: RefCell<HashMap<u32, Frame>> = RefCell::default();
}

/// Called by the `frame_tags` mixin for every item frame while names are drawn.
pub fn frame(id: u32, glow: bool, pos: [f64; 3], item: Option<(String, u32, Option<String>)>) {
    FRAMES.with_borrow_mut(|f| f.insert(id, Frame { glow, pos, item }));
}

enum Tagged {
    Entity(EntityRef),
    /// A framed item, with its custom name.
    Item(ItemStack, Option<String>),
}

struct Nametags {
    entities: Setting<Vec<String>>,
    scale: Setting<f64>,
    ignore_self: Setting<bool>,
    ignore_friends: Setting<bool>,
    ignore_bots: Setting<bool>,
    culling: Setting<bool>,
    culling_range: Setting<f64>,
    culling_count: Setting<i32>,
    health: Setting<bool>,
    display_name: Setting<bool>,
    gamemode: Setting<bool>,
    distance: Setting<bool>,
    ping: Setting<bool>,
    items: Setting<bool>,
    item_spacing: Setting<f64>,
    ignore_empty: Setting<bool>,
    durability: Setting<Durability>,
    enchants: Setting<bool>,
    shown_enchantments: Setting<Vec<String>>,
    enchant_position: Setting<Position>,
    enchant_length: Setting<i32>,
    enchant_scale: Setting<f64>,
    item_count: Setting<bool>,
    background: Setting<Color>,
    name_color: Setting<Color>,
    ping_color: Setting<Color>,
    gamemode_color: Setting<Color>,
    distance_mode: Setting<DistanceColorMode>,
    distance_color: Setting<Color>,
    list: Vec<EntityRef>,
}

fn make(settings: &Settings) -> Nametags {
    let g = settings.default_group();
    let players = settings.group("Players");
    let items_group = settings.group("Items");
    let render = settings.group("Render");

    let entities = g.add(list(ListOf::EntityType, "entities", "Select entities to draw nametags on.", &["minecraft:player", "minecraft:item"]));
    let scale = g.add(double("scale", "The scale of the nametag.", 1.1).min(0.1));
    let ignore_self = g.add(boolean("ignore-self", "Ignore yourself when in third person or freecam.", true));
    let ignore_friends = g.add(boolean("ignore-friends", "Ignore rendering nametags for friends.", false));
    let ignore_bots = g.add(boolean("ignore-bots", "Only render non-bot nametags.", true));
    let culling = g.add(boolean("culling", "Only render a certain number of nametags at a certain distance.", false));
    let c = culling.clone();
    let culling_range = g.add(
        double("culling-range", "Only render nametags within this distance of your player.", 20.0)
            .min(0.0)
            .slider_max(200.0)
            .visible(move || c.get()),
    );
    let c = culling.clone();
    let culling_count = g.add(int("culling-count", "Only render this many nametags.", 50).min(1).slider(1, 100).visible(move || c.get()));

    let health = players.add(boolean("health", "Shows the player's health.", true));
    let display_name = players.add(boolean("use-display-name", "Uses the players server display name instead of their account name.", false));
    let gamemode = players.add(boolean("gamemode", "Shows the player's GameMode.", false));
    let distance = players.add(boolean("distance", "Shows the distance between you and the player.", false));
    let ping = players.add(boolean("ping", "Shows the player's ping.", true));
    let items = players.add(boolean("items", "Displays armor and hand items above the name tags.", true));
    let i = items.clone();
    let item_spacing = players.add(double("item-spacing", "The spacing between items.", 2.0).range(0, 10).visible(move || i.get()));
    let i = items.clone();
    let ignore_empty = players.add(boolean("ignore-empty-slots", "Doesn't add spacing where an empty item stack would be.", true).visible(move || i.get()));
    let i = items.clone();
    let durability = players.add(
        Durability::setting("durability", "Displays item durability as either a total, percentage, or neither.", Durability::None)
            .visible(move || i.get()),
    );
    let i = items.clone();
    let enchants = players.add(boolean("display-enchants", "Displays item enchantments on the items.", false).visible(move || i.get()));
    let shown = {
        let (i, e) = (items.clone(), enchants.clone());
        move || i.get() && e.get()
    };
    let v = shown.clone();
    let shown_enchantments = players.add(
        list(ListOf::Enchantment, "shown-enchantments", "The enchantments that are shown on nametags.", &[
            "minecraft:protection",
            "minecraft:blast_protection",
            "minecraft:fire_protection",
            "minecraft:projectile_protection",
        ])
        .visible(v),
    );
    let v = shown.clone();
    let enchant_position =
        players.add(Position::setting("enchantment-position", "Where the enchantments are rendered.", Position::Above).visible(v));
    let v = shown.clone();
    let enchant_length = players.add(
        int("enchant-name-length", "The length enchantment names are trimmed to.", 3).range(1, 5).slider(1, 5).visible(v),
    );
    let v = shown.clone();
    let enchant_scale =
        players.add(double("enchant-text-scale", "The scale of the enchantment text.", 1.0).range(0.1, 2).slider(0.1, 2).visible(v));

    let item_count = items_group.add(boolean("show-count", "Displays the number of items in the stack.", true));

    let background = render.add(color("background-color", "The color of the nametag background.", rgba(0, 0, 0, 75)));
    let name_color = render.add(color("name-color", "The color of the nametag names.", rgba(255, 255, 255, 255)));
    let p = ping.clone();
    let ping_color = render.add(color("ping-color", "The color of the nametag ping.", rgba(20, 170, 170, 255)).visible(move || p.get()));
    let g2 = gamemode.clone();
    let gamemode_color =
        render.add(color("gamemode-color", "The color of the nametag gamemode.", rgba(232, 185, 35, 255)).visible(move || g2.get()));
    let d = distance.clone();
    let distance_mode = render.add(
        DistanceColorMode::setting("distance-color-mode", "The mode to color the nametag distance with.", DistanceColorMode::Gradient)
            .visible(move || d.get()),
    );
    let (d, m) = (distance.clone(), distance_mode.clone());
    let distance_color = render.add(
        color("distance-color", "The color of the nametag distance.", rgba(150, 150, 150, 255))
            .visible(move || d.get() && m.get() == DistanceColorMode::Flat),
    );

    VALUES.set(Some((entities.clone(), ignore_bots.clone())));
    Nametags {
        entities,
        scale,
        ignore_self,
        ignore_friends,
        ignore_bots,
        culling,
        culling_range,
        culling_count,
        health,
        display_name,
        gamemode,
        distance,
        ping,
        items,
        item_spacing,
        ignore_empty,
        durability,
        enchants,
        shown_enchantments,
        enchant_position,
        enchant_length,
        enchant_scale,
        item_count,
        background,
        name_color,
        ping_color,
        gamemode_color,
        distance_mode,
        distance_color,
        list: Vec::new(),
    }
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "nametags", "Displays customizable nametags above players, items and other entities."),
        |s| make(s),
    );
}

thread_local! {
    /// What the client API does not tell, copied from the game before a frame's entities (`native/esp.rs`):
    /// the fuses of primed TNT and TNT minecarts, and the players' names with their team's prefix and suffix.
    static FUSES: RefCell<HashMap<u32, i32>> = RefCell::default();
    static DISPLAY_NAMES: RefCell<HashMap<String, String>> = RefCell::default();
}

pub fn wanted() -> bool {
    crate::modules::is_active("nametags")
}

thread_local! {
    static VALUES: RefCell<Option<(Setting<Vec<String>>, Setting<bool>)>> = const { RefCell::new(None) };
}

/// `getNameTag`: with this module's tag over a player, the game's own is left out.
pub fn replaces_player(host: &dyn ClientHost, id: u32) -> bool {
    if !wanted() {
        return false;
    }
    let Some((entities, ignore_bots)) = VALUES.with_borrow(Clone::clone) else { return false };
    entities.with(|e| e.iter().any(|k| k == "minecraft:player"))
        && !(ignore_bots.get()
            && utils::entities(host)
                .into_iter()
                .find(|e| e.id() == id)
                .and_then(|e| e.name(host))
                .is_none_or(|name| tab_entry(host, &name).is_none()))
}

pub fn copied(fuses: impl Iterator<Item = (u32, i32)>, names: impl Iterator<Item = (String, String)>) {
    FUSES.set(fuses.collect());
    DISPLAY_NAMES.set(names.collect());
}

/// `ticksToTime`.
fn ticks_to_time(ticks: i32) -> String {
    if ticks > 20 * 3600 {
        format!("{} h", ticks / 20 / 3600)
    } else if ticks > 20 * 60 {
        format!("{} m", ticks / 20 / 60)
    } else {
        format!("{}.{} s", ticks / 20, (ticks % 20) / 2)
    }
}

/// The tab list's game mode and latency for a player, by profile name.
pub(crate) fn tab_entry(host: &dyn ClientHost, name: &str) -> Option<(GameMode, i32)> {
    let list = host.client_session().client_tab_list()?;
    list.entries.iter().find(|e| e.name == name).map(|e| (e.game_mode, e.latency))
}

/// `entity.getType().getDescription().getString()`.
fn type_name(host: &dyn ClientHost, kind: &str) -> String {
    let key = format!("entity.{}", kind.replacen(':', ".", 1));
    host.translate(&key).unwrap_or(key)
}

/// The enchantments on a stack (`getEnchantmentsForCrafting`: a book's stored ones).
pub(crate) fn enchantments(stack: &ItemStack) -> Vec<(String, u32)> {
    let stored = stack.stored_enchantments();
    if stored.is_empty() { stack.enchantments() } else { stored }
}

/// `ItemStack.getHoverName`: the custom name, else the item's (a potion's by its effect).
fn hover_name(host: &dyn ClientHost, stack: &ItemStack) -> String {
    if let Some(name) = stack.display_name_plain(host) {
        return name;
    }
    let Some(id) = crate::inv::id_of(host, stack.item()) else { return String::new() };
    let path = id.replacen(':', ".", 1);
    let potion = stack.components().and_then(|c| {
        c.as_nbt().iter().find(|(k, _)| k.to_string_lossy() == "minecraft:potion_contents").and_then(|(_, v)| match v {
            mod_api::Tag::Compound(c) => c.iter().find(|(k, _)| k.to_string_lossy() == "potion").and_then(|(_, p)| match p {
                mod_api::Tag::String(s) => Some(s.to_string_lossy().to_string()),
                _ => None,
            }),
            _ => None,
        })
    });
    if let Some(potion) = potion {
        let effect = potion.rsplit(':').next().unwrap_or_default().trim_start_matches("long_").trim_start_matches("strong_");
        if let Some(name) = host.translate(&format!("item.{path}.effect.{effect}")) {
            return name;
        }
    }
    host.translate(&format!("item.{path}"))
        .or_else(|| host.translate(&format!("block.{path}")))
        .unwrap_or(id)
}

/// `Utils.getEnchantSimpleName` with its level.
fn enchant_label(host: &dyn ClientHost, id: &str, level: u32, length: i32) -> String {
    let key = format!("enchantment.{}", id.replacen(':', ".", 1));
    let name = host.translate(&key).unwrap_or(key);
    let short: String = name.chars().take(length.max(0) as usize).collect();
    format!("{short} {level}")
}

/// `ItemStack.getBarColor`.
fn bar_color(left: f32, max: f32) -> Color {
    let hue = (left / max).max(0.0) / 3.0;
    // `Mth.hsvToRgb(hue, 1, 1)` for hues up to a third: red to green through yellow
    let h = hue * 6.0;
    let (r, g) = if h < 1.0 { (1.0, h) } else { ((2.0 - h).max(0.0), 1.0) };
    rgba((r * 255.0) as i32, (g * 255.0) as i32, 0, 255)
}

impl Nametags {
    fn render_count(&self, len: usize) -> usize {
        if self.culling.get() { (self.culling_count.get().max(0) as usize).min(len) } else { len }
    }

    fn equipment(host: &dyn ClientHost, e: EntityRef) -> [Option<ItemStack>; 6] {
        [
            EquipmentSlot::MainHand,
            EquipmentSlot::Head,
            EquipmentSlot::Chest,
            EquipmentSlot::Legs,
            EquipmentSlot::Feet,
            EquipmentSlot::OffHand,
        ]
        .map(|slot| crate::mobs::equipment(host, e, slot))
    }

    /// The name, health, ping and distance line of a player, then the items above it.
    #[allow(clippy::too_many_arguments)]
    fn player(&self, host: &dyn ClientHost, r: &mut Renderer, e: EntityRef, at: [f64; 2], scale: f64, camera: [f64; 3]) {
        let mut name = e.name(host).unwrap_or_default();
        let entry = tab_entry(host, &name);
        if utils::me(host) == Some(e) {
            name = crate::modules::player::name_protect::get_name(name);
        } else if self.display_name.get()
            && let Some(display) = DISPLAY_NAMES.with_borrow(|n| n.get(&name).cloned())
        {
            name = display;
        }
        let mode = match entry.map(|(mode, _)| mode) {
            Some(GameMode::Spectator) => "Sp",
            Some(GameMode::Survival) => "S",
            Some(GameMode::Creative) => "C",
            Some(GameMode::Adventure) => "A",
            _ => "BOT",
        };
        let mode_text = format!("[{mode}] ");
        let name_color = utils::player_color(host, e, self.name_color.get());

        let absorption = crate::mobs::absorption(host, e);
        let current = crate::mobs::health(host, e).unwrap_or(0.0);
        let max = crate::mobs::max_health(host, e).unwrap_or(20.0);
        let total = (current + absorption).round() as i32;
        let share = total as f64 / (max + absorption) as f64;
        let health_text = format!(" {total}");
        let health_color = col(if share <= 0.333 { RED } else if share <= 0.666 { AMBER } else { GREEN });

        let ping_text = format!(" [{}ms]", entry.map_or(0, |(_, latency)| latency));
        let distance = utils::distance_to_camera(host, camera, e);
        let distance_text = format!(" {:?}m", (distance * 10.0).round() / 10.0);

        let freecam = crate::modules::get("freecam").is_some_and(|m| m.is_active());
        let show_distance = self.distance.get() && (host.camera_entity() != Some(e) || freecam);
        let (idle, shadow) = (Writer::idle(), custom());
        let mut total_width = idle.width(&name, shadow);
        if self.health.get() {
            total_width += idle.width(&health_text, shadow);
        }
        if self.gamemode.get() {
            total_width += idle.width(&mode_text, shadow);
        }
        if self.ping.get() {
            total_width += idle.width(&ping_text, shadow);
        }
        if show_distance {
            total_width += idle.width(&distance_text, shadow);
        }
        let h = idle.height(shadow);
        let items = if self.items.get() { Some(Self::equipment(host, e)) } else { None };
        if !self.items.get() && self.enchants.get() {
            self.enchants.set(false);
        }

        // item columns and their enchantment lines
        let mut widths = [0.0f64; 6];
        let mut lines: [Vec<(String, bool)>; 6] = Default::default();
        let mut has_items = false;
        let mut most = 0;
        if let Some(items) = &items {
            let shown = self.shown_enchantments.get();
            for (i, stack) in items.iter().enumerate() {
                if widths[i] == 0.0 && (!self.ignore_empty.get() || stack.is_some()) {
                    widths[i] = 32.0 + self.item_spacing.get();
                }
                let Some(stack) = stack else { continue };
                has_items = true;
                if self.enchants.get() {
                    for (id, level) in enchantments(stack) {
                        if !shown.contains(&id) {
                            continue;
                        }
                        let label = enchant_label(host, &id, level, self.enchant_length.get());
                        widths[i] = widths[i].max(idle.width(&label, shadow) / 2.0);
                        let curse = matches!(id.as_str(), "minecraft:binding_curse" | "minecraft:vanishing_curse");
                        lines[i].push((label, curse));
                    }
                    most = most.max(lines[i].len());
                }
            }
        }
        let items_height = if has_items { 32.0 } else { 0.0 };
        let items_width: f64 = widths.iter().sum();
        let top = -h - 7.0 - items_height;

        let background = self.background.get();
        nametag::around(r, at, scale, |r| {
            let half = total_width / 2.0;
            let big = Writer::begin_big(1.0);
            nametag::background(r, -half, -h, total_width, h, background);
            let (mut x, y) = (-half, -h);
            if self.gamemode.get() {
                x = big.render(r, &mode_text, x, y, self.gamemode_color.get(), shadow);
            }
            x = big.render(r, &name, x, y, name_color, shadow);
            if self.health.get() {
                x = big.render(r, &health_text, x, y, health_color, shadow);
            }
            if self.ping.get() {
                x = big.render(r, &ping_text, x, y, self.ping_color.get(), shadow);
            }
            if show_distance {
                let color = match self.distance_mode.get() {
                    DistanceColorMode::Flat => self.distance_color.get(),
                    DistanceColorMode::Gradient => utils::color_from_distance(distance),
                };
                big.render(r, &distance_text, x, y, color, shadow);
            }
        });

        let Some(items) = items else { return };
        // the icons are drawn in screen space; everything over them after
        let screen = |x: f64, y: f64| [at[0] + x * scale, at[1] + y * scale];
        let mut x = -items_width / 2.0;
        for (i, stack) in items.iter().enumerate() {
            if let Some(stack) = stack {
                let [sx, sy] = screen(x.trunc(), top.trunc());
                r.sized_stack(stack, sx, sy, 32.0 * scale);
            }
            x += widths[i];
        }
        let mut x = -items_width / 2.0;
        nametag::around(r, at, scale, |r| {
            for (i, stack) in items.iter().enumerate() {
                if let Some(stack) = stack {
                    item_count(r, stack.count(), x.trunc(), top.trunc(), 2.0);
                    let max = crate::inv::max_damage(host, stack);
                    if max > 0 && self.durability.get() != Durability::None {
                        let left = max as i64 - stack.damage() as i64;
                        let label = match self.durability.get() {
                            // `%.0f` rounds a half up
                            Durability::Percentage => format!("{}%", (f64::from(left as f32 * 100.0 / max as f32) + 0.5).floor()),
                            _ => left.to_string(),
                        };
                        Writer::begin_big(0.75).render(r, &label, x.trunc(), top.trunc(), bar_color(left as f32, max as f32), true);
                    }
                }
                if most > 0 && self.enchants.get() {
                    let text = Writer::begin_big(0.5 * self.enchant_scale.get());
                    let line = text.height(shadow);
                    let count = lines[i].len() as f64;
                    let add = match self.enchant_position.get() {
                        Position::Above => -((count + 1.0) * line),
                        Position::OnTop => (items_height - count * line) / 2.0,
                    };
                    let mut down = 0.0;
                    for (label, curse) in &lines[i] {
                        let lx = x + (widths[i] - text.width(label, shadow)) / 2.0;
                        text.render(r, label, lx, top + add + down, col(if *curse { RED } else { WHITE }), shadow);
                        down += line;
                    }
                }
                x += widths[i];
            }
        });
    }

    /// A tag of up to two texts, centred over the point.
    fn simple(&self, r: &mut Renderer, at: [f64; 2], scale: f64, first: (&str, Color), second: Option<(&str, Color)>) {
        let (idle, shadow) = (Writer::idle(), custom());
        let total = idle.width(first.0, shadow) + second.map_or(0.0, |(t, _)| idle.width(t, shadow));
        let h = idle.height(shadow);
        let background = self.background.get();
        nametag::around(r, at, scale, |r| {
            nametag::background(r, -total / 2.0, -h, total, h, background);
            let big = Writer::begin_big(1.0);
            let x = big.render(r, first.0, -total / 2.0, -h, first.1, shadow);
            if let Some((t, c)) = second {
                big.render(r, t, x, -h, c, shadow);
            }
        });
    }

    fn item(&self, host: &dyn ClientHost, r: &mut Renderer, stack: &ItemStack, custom: Option<&str>, at: [f64; 2], scale: f64) {
        let name = custom.map(str::to_owned).unwrap_or_else(|| hover_name(host, stack));
        let count = format!(" x{}", stack.count());
        let count = self.item_count.get().then_some((count.as_str(), col(GOLD)));
        self.simple(r, at, scale, (&name, self.name_color.get()), count);
    }

    fn living(&self, host: &dyn ClientHost, r: &mut Renderer, e: EntityRef, at: [f64; 2], scale: f64) {
        let name = format!("{} ", type_name(host, &utils::kind(host, e)));
        let absorption = crate::mobs::absorption(host, e);
        let current = crate::mobs::health(host, e).unwrap_or(0.0);
        let max = crate::mobs::max_health(host, e).unwrap_or(0.0);
        let total = (current + absorption).round() as i32;
        let share = total as f64 / (max + absorption) as f64;
        let color = col(if share <= 0.333 { RED } else if share <= 0.666 { AMBER } else { GREEN });
        self.simple(r, at, scale, (&name, self.name_color.get()), Some((&total.to_string(), color)));
    }
}

/// `itemDecorations`' count, on a 16 pixel icon drawn `k` times as large at `(x, y)`.
fn item_count(r: &mut Renderer, count: u32, x: f64, y: f64, k: f64) {
    if count <= 1 {
        return;
    }
    let label = count.to_string();
    let lx = x + (17.0 - crate::gui::vanilla_width(&label)) * k;
    let ly = y + 9.0 * k;
    r.push(vec![mod_api::client::hud_layout::PoseOp::Translate(lx as f32, ly as f32), mod_api::client::hud_layout::PoseOp::Scale(k as f32, k as f32)]);
    r.line(mod_api::Text::literal(label), 0xFFFF_FFFF, true);
    r.pop();
}

impl Behaviour for Nametags {
    fn info_string(&self) -> Option<String> {
        Some(self.render_count(self.list.len()).to_string())
    }

    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let host: &dyn ClientHost = host;
        self.list.clear();
        let Some(camera) = host.camera() else { return };
        let freecam = crate::modules::get("freecam").is_some_and(|m| m.is_active());
        let first_person = host.camera_type() == mod_api::CameraType::FirstPerson;
        let me = utils::player_entity(host);
        let wanted = self.entities.get();
        let range = self.culling_range.get();
        let mut found = Vec::new();
        for e in utils::entities(host) {
            let kind = utils::kind(host, e);
            // frames come from the name tag pass
            if !wanted.contains(&kind) || kind.ends_with("item_frame") {
                continue;
            }
            if kind == "minecraft:player" {
                if (self.ignore_self.get() || (!freecam && first_person)) && me == Some(e) {
                    continue;
                }
                let name = e.name(host).unwrap_or_default();
                if self.ignore_bots.get() && tab_entry(host, &name).is_none() {
                    continue;
                }
                if self.ignore_friends.get() && utils::is_friend(host, e) {
                    continue;
                }
            }
            let Some(pos) = e.position(host) else { continue };
            let d = utils::squared_distance(camera.position, pos);
            if !self.culling.get() || d <= range * range {
                found.push((d, e));
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.list = found.into_iter().map(|(_, e)| e).collect();
    }

    fn render_2d(&mut self, _: &Module, host: &dyn ClientHost, draw: &mut dyn DrawContext) {
        let frames = FRAMES.with_borrow_mut(std::mem::take);
        let Some(camera) = host.camera() else { return };
        let window = utils::window(host);
        let partial = camera.partial_tick;
        let wanted = self.entities.get();
        let range = self.culling_range.get();
        // nearest first: entities as the last tick sorted them, frames merged by distance
        let mut tags: Vec<(f64, [f64; 3], Tagged)> = Vec::new();
        for &e in &self.list {
            let Some(mut pos) = utils::lerped_position(host, e, partial) else { continue };
            let Some(feet) = e.position(host) else { continue };
            let d = utils::squared_distance(camera.position, feet);
            let eye = e.eye_position(host).map_or(0.0, |p| p[1] - feet[1]);
            pos[1] += eye + if utils::kind(host, e) == "minecraft:item" { 0.2 } else { 0.5 };
            tags.push((d, pos, Tagged::Entity(e)));
        }
        for frame in frames.into_values() {
            let kind = if frame.glow { "minecraft:glow_item_frame" } else { "minecraft:item_frame" };
            let d = utils::squared_distance(camera.position, frame.pos);
            if !wanted.iter().any(|w| w == kind) || (self.culling.get() && d > range * range) {
                continue;
            }
            let Some((id, count, custom)) = frame.item else { continue };
            let Some(stack) = mod_api::Identifier::parse(&id)
                .ok()
                .and_then(|i| host.item_key(&i))
                .and_then(|k| ItemStack::new(k, count.max(1)))
            else {
                continue;
            };
            let mut pos = frame.pos;
            pos[1] += 0.2;
            tags.push((d, pos, Tagged::Item(stack, custom)));
        }
        let mut order: Vec<usize> = (0..tags.len()).collect();
        order.sort_by(|&a, &b| tags[a].0.total_cmp(&tags[b].0));
        let count = self.render_count(order.len());

        let mut r = Renderer::new();
        for &index in order[..count].iter().rev() {
            let (_, pos, tag) = &tags[index];
            let Some((at, scale)) = nametag::to_2d(&camera, window, *pos, self.scale.get(), true) else { continue };
            match tag {
                Tagged::Item(stack, custom) => self.item(host, &mut r, stack, custom.as_deref(), at, scale),
                Tagged::Entity(e) => {
                    let e = *e;
                    if utils::kind(host, e) == "minecraft:player" {
                        self.player(host, &mut r, e, at, scale, camera.position);
                    } else if utils::kind(host, e) == "minecraft:item" {
                        if let Some((stack, custom)) = crate::mobs::dropped_item(host, e) {
                            self.item(host, &mut r, &stack, custom.as_deref(), at, scale);
                        }
                    } else if matches!(utils::kind(host, e).as_str(), "minecraft:tnt" | "minecraft:tnt_minecart") {
                        let fuse = FUSES.with_borrow(|f| f.get(&e.id()).copied()).unwrap_or(-1);
                        self.simple(&mut r, at, scale, (&ticks_to_time(fuse), self.name_color.get()), None);
                    } else if crate::mobs::is_living(host, e) {
                        self.living(host, &mut r, e, at, scale);
                    } else {
                        let name = type_name(host, &utils::kind(host, e));
                        self.simple(&mut r, at, scale, (&name, self.name_color.get()), None);
                    }
                }
            }
        }
        r.finish(draw, host, crate::gui::gui_scale(host));
    }
}
