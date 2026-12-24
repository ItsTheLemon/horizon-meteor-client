//! `systems.modules.render.NoRender`. Hooks in lib.rs and the mixins under `mixin/render/no_*.rs` ask
//! [`on`] / [`listed`] whether to hide something.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, list};
use mod_api::ClientHost;
use std::cell::RefCell;

crate::meteor_enum!(
    enum BannerRenderMode { Everything => "Everything", Pillar => "Pillar", None => "None" }
);

#[derive(Clone)]
pub struct Values {
    pub portal_overlay: Setting<bool>,
    pub spyglass_overlay: Setting<bool>,
    pub nausea: Setting<bool>,
    pub pumpkin_overlay: Setting<bool>,
    pub powdered_snow_overlay: Setting<bool>,
    pub fire_overlay: Setting<bool>,
    pub liquid_overlay: Setting<bool>,
    pub in_wall_overlay: Setting<bool>,
    pub vignette: Setting<bool>,
    pub gui_background: Setting<bool>,
    pub totem_animation: Setting<bool>,
    pub eating_particles: Setting<bool>,
    pub enchantment_glint: Setting<bool>,
    pub boss_bar: Setting<bool>,
    pub scoreboard: Setting<bool>,
    pub crosshair: Setting<bool>,
    pub title: Setting<bool>,
    pub held_item_name: Setting<bool>,
    pub obfuscation: Setting<bool>,
    pub potion_icons: Setting<bool>,
    pub message_signature_indicator: Setting<bool>,
    pub weather: Setting<bool>,
    pub world_border: Setting<bool>,
    pub blindness: Setting<bool>,
    pub darkness: Setting<bool>,
    pub fog: Setting<bool>,
    pub enchantment_table_book: Setting<bool>,
    pub sign_text: Setting<bool>,
    pub block_break_overlay: Setting<bool>,
    pub beacon_beams: Setting<bool>,
    pub falling_blocks: Setting<bool>,
    pub cave_culling: Setting<bool>,
    pub map_markers: Setting<bool>,
    pub map_contents: Setting<bool>,
    pub firework_explosions: Setting<bool>,
    pub barrier_invisibility: Setting<bool>,
    pub texture_rotations: Setting<bool>,
    pub drop_spawn_packets: Setting<bool>,
    pub armor: Setting<bool>,
    pub invisibility: Setting<bool>,
    pub glowing: Setting<bool>,
    pub spawner_entities: Setting<bool>,
    pub dead_entities: Setting<bool>,
    pub nametags: Setting<bool>,
    pub banners: Setting<BannerRenderMode>,
    pub particles: Setting<Vec<String>>,
    pub block_entities: Setting<Vec<String>>,
    pub entities: Setting<Vec<String>>,
}

/// In Java's order within each group.
fn make(settings: &Settings) -> Values {
    let overlay = settings.group("Overlay");
    let hud = settings.group("HUD");
    let world = settings.group("World");
    let entity = settings.group("Entity");
    let portal_overlay = overlay.add(boolean("portal-overlay", "Disables rendering of the nether portal overlay.", false));
    let spyglass_overlay = overlay.add(boolean("spyglass-overlay", "Disables rendering of the spyglass overlay.", false));
    let nausea = overlay.add(boolean("nausea", "Disables rendering of the nausea overlay.", false));
    let pumpkin_overlay = overlay.add(boolean("pumpkin-overlay", "Disables rendering of the pumpkin head overlay", false));
    let powdered_snow_overlay = overlay.add(boolean("powdered-snow-overlay", "Disables rendering of the powdered snow overlay.", false));
    let fire_overlay = overlay.add(boolean("fire-overlay", "Disables rendering of the fire overlay.", false));
    let liquid_overlay = overlay.add(boolean("liquid-overlay", "Disables rendering of the liquid overlay.", false));
    let in_wall_overlay = overlay.add(boolean("in-wall-overlay", "Disables rendering of the overlay when inside blocks.", false));
    let vignette = overlay.add(boolean("vignette", "Disables rendering of the vignette overlay.", false));
    let gui_background = overlay.add(boolean("gui-background", "Disables rendering of the GUI background overlay.", false));
    let totem_animation = overlay.add(boolean("totem-animation", "Disables rendering of the totem animation when you pop a totem.", false));
    let eating_particles = overlay.add(boolean("eating-particles", "Disables rendering of eating particles.", false));
    let enchantment_glint = overlay.add(boolean("enchantment-glint", "Disables rending of the enchantment glint.", false));
    let boss_bar = hud.add(boolean("boss-bar", "Disable rendering of boss bars.", false));
    let scoreboard = hud.add(boolean("scoreboard", "Disable rendering of the scoreboard.", false));
    let crosshair = hud.add(boolean("crosshair", "Disables rendering of the crosshair.", false));
    let title = hud.add(boolean("title", "Disables rendering of the title.", false));
    let held_item_name = hud.add(boolean("held-item-name", "Disables rendering of the held item name.", false));
    let obfuscation = hud.add(boolean("obfuscation", "Disables obfuscation styling of characters. [Not available on official Horizon]", false));
    let potion_icons = hud.add(boolean("potion-icons", "Disables rendering of status effect icons.", false));
    let message_signature_indicator = hud.add(boolean("message-signature-indicator", "Disables chat message signature indicator on the left of the message.", false));
    let weather = world.add(boolean("weather", "Disables rendering of weather.", false));
    let world_border = world.add(boolean("world-border", "Disables rendering of the world border.", false));
    let blindness = world.add(boolean("blindness", "Disables rendering of blindness.", false));
    let darkness = world.add(boolean("darkness", "Disables rendering of darkness.", false));
    let fog = world.add(boolean("fog", "Disables rendering of fog.", false));
    let enchantment_table_book = world.add(boolean("enchantment-table-book", "Disables rendering of books above enchanting tables.", false));
    let sign_text = world.add(boolean("sign-text", "Disables rendering of text on signs.", false));
    let block_break_overlay = world.add(boolean("block-break-overlay", "Disables rendering of block-break overlay.", false));
    let beacon_beams = world.add(boolean("beacon-beams", "Disables rendering of beacon beams.", false));
    let falling_blocks = world.add(boolean("falling-blocks", "Disables rendering of falling blocks.", false));
    let cave_culling = world.add(boolean("cave-culling", "Disables Minecraft's cave culling algorithm.", false));
    let map_markers = world.add(boolean("map-markers", "Disables markers on maps.", false));
    let map_contents = world.add(boolean("map-contents", "Disable rendering of maps.", false));
    let banners = world.add(BannerRenderMode::setting("banners", "Changes rendering of banners. [Pillar is not available on official Horizon and shows the whole banner]", BannerRenderMode::Everything));
    let firework_explosions = world.add(boolean("firework-explosions", "Disables rendering of firework explosions.", false));
    let particles = world.add(list(ListOf::ParticleType, "particles", "Particles to not render.", &[]));
    let barrier_invisibility = world.add(boolean("barrier-invisibility", "Disables barriers being invisible when not holding one.", false));
    let texture_rotations = world.add(boolean("texture-rotations", "Changes texture rotations and model offsets to use a constant value instead of the block position. [Not available on official Horizon]", false));
    let block_entities = world.add(list(ListOf::Block, "block-entities", "Block entities (chest, shulker block, etc.) to not render.", &[]).filter(crate::filters::block_entity));
    let entities = entity.add(list(ListOf::EntityType, "entities", "Disables rendering of selected entities.", &[]));
    let drop_spawn_packets = entity.add(boolean("drop-spawn-packets", "WARNING! Drops all spawn packets of entities selected in the above list.", false));
    let armor = entity.add(boolean("armor", "Disables rendering of armor on entities.", false));
    let invisibility = entity.add(boolean("invisibility", "Shows invisible entities.", false));
    let glowing = entity.add(boolean("glowing", "Disables rendering of the glowing effect", false));
    let spawner_entities = entity.add(boolean("spawner-entities", "Disables rendering of spinning mobs inside of mob spawners", false));
    let dead_entities = entity.add(boolean("dead-entities", "Disables rendering of dead entities", false));
    let nametags = entity.add(boolean("nametags", "Disables rendering of entity nametags", false));
    Values {
        portal_overlay, spyglass_overlay, nausea, pumpkin_overlay, powdered_snow_overlay, fire_overlay, liquid_overlay, in_wall_overlay, vignette, gui_background, totem_animation, eating_particles, enchantment_glint, boss_bar, scoreboard, crosshair, title, held_item_name, obfuscation, potion_icons, message_signature_indicator, weather, world_border, blindness, darkness, fog, enchantment_table_book, sign_text, block_break_overlay, beacon_beams, falling_blocks, cave_culling, map_markers, map_contents, firework_explosions, barrier_invisibility, texture_rotations, drop_spawn_packets, armor, invisibility, glowing, spawner_entities, dead_entities, nametags,
        banners,
        particles,
        block_entities,
        entities,
    }
}

thread_local! {
    static VALUES: RefCell<Option<(std::rc::Rc<Module>, Values)>> = RefCell::default();
}

/// `isActive() && setting.get()`.
pub fn on(pick: impl Fn(&Values) -> &Setting<bool>) -> bool {
    VALUES.with_borrow(|v| v.as_ref().is_some_and(|(m, v)| m.is_active() && pick(v).get()))
}

/// Whether the active module's list `pick` holds `id`.
pub fn listed(pick: impl Fn(&Values) -> &Setting<Vec<String>>, id: &str) -> bool {
    VALUES.with_borrow(|v| v.as_ref().is_some_and(|(m, v)| m.is_active() && pick(v).get().iter().any(|x| x == id)))
}

/// Whether an entry of the active module's list `pick` passes `is`.
pub fn any_listed(pick: impl Fn(&Values) -> &Setting<Vec<String>>, is: impl Fn(&str) -> bool) -> bool {
    VALUES.with_borrow(|v| v.as_ref().is_some_and(|(m, v)| m.is_active() && pick(v).get().iter().any(|x| is(x))))
}

/// Vanilla's items with the `food` component.
const FOOD: &[&str] = &[
    "apple", "baked_potato", "beef", "beetroot", "beetroot_soup", "bread", "carrot", "chicken", "chorus_fruit", "cod",
    "cooked_beef", "cooked_chicken", "cooked_cod", "cooked_mutton", "cooked_porkchop", "cooked_rabbit", "cooked_salmon",
    "cookie", "dried_kelp", "enchanted_golden_apple", "glow_berries", "golden_apple", "golden_carrot", "honey_bottle",
    "melon_slice", "mushroom_stew", "mutton", "poisonous_potato", "porkchop", "potato", "pufferfish", "pumpkin_pie",
    "rabbit", "rabbit_stew", "rotten_flesh", "salmon", "spider_eye", "suspicious_stew", "sweet_berries", "tropical_fish",
];

static FOOD_KEYS: std::sync::OnceLock<Vec<mod_api::ItemKey>> = std::sync::OnceLock::new();

/// Looks the food keys up once, while a host is at hand (the particle event has none).
pub fn resolve_food(host: &dyn ClientHost) {
    FOOD_KEYS.get_or_init(|| {
        FOOD.iter()
            .filter_map(|id| mod_api::Identifier::parse(&format!("minecraft:{id}")).ok())
            .filter_map(|id| host.item_key(&id))
            .collect()
    });
}

pub fn is_food(item: mod_api::ItemKey) -> bool {
    FOOD_KEYS.get().is_some_and(|keys| keys.contains(&item))
}

/// Whether the block entity of block `name` is not to be drawn: `block-entities`, `sign-text`
/// (a sign's block entity draws only its text), `enchantment-table-book` and `banners`.
pub fn hides_block_entity(name: &str) -> bool {
    listed(|v| &v.block_entities, name)
        || (name.ends_with("_sign") && on(|v| &v.sign_text))
        || (name == "minecraft:enchanting_table" && on(|v| &v.enchantment_table_book))
        || (name.ends_with("_banner")
            && VALUES.with_borrow(|v| v.as_ref().is_some_and(|(m, v)| m.is_active() && v.banners.get() == BannerRenderMode::None)))
}

/// `ChunkOcclusionEvent`, cancelled by NoRender, Freecam, Xray and WallHack.
pub fn cave_culling_off() -> bool {
    use crate::modules::is_active;
    on(|v| &v.cave_culling) || is_active("freecam") || is_active("xray") || super::wall_hack::culls_nothing()
}

struct NoRender;

pub fn register() {
    let mut made = None;
    crate::modules::add(
        Info::new(Category::Render, "no-render", "Disables certain animations or overlays from rendering."),
        |s| {
            made = Some(make(s));
            NoRender
        },
    );
    VALUES.with_borrow_mut(|v| *v = crate::modules::get("no-render").zip(made));
}

impl Behaviour for NoRender {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {}
}
