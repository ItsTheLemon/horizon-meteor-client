//! `systems.modules.render.BetterTooltips`, with `ContainerTooltipComponent`,
//! `BannerTooltipComponent`, `EntityTooltipComponent`, `EChestMemory` and `PeekScreen`.
use crate::gui::theme::{Col, Theme};
use crate::gui::widget::{Base, Cx, Widget, base_impl};
use crate::gui::{Page, render::Renderer};
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Keybind, Setting, Settings, boolean, double, keybind};
use mod_api::{
    ClientHost, Compound, DrawContext, GuiEntity, GuiEntityLook, GuiEntityView, Identifier, ItemPart, ItemStack,
    ItemTooltipEvent, Tag, Text, TooltipComponentDrawEvent, TooltipComponentEvent,
};
use mod_api::text::TextStyle;
use std::cell::RefCell;
use std::rc::Rc;

crate::meteor_enum!(
    pub enum DisplayWhen { Keybind => "Keybind", Always => "Always" }
);
crate::meteor_enum!(
    pub enum SortSize { Bytes => "Bytes", Kilobytes => "Kilobytes", Megabytes => "Megabytes", Dynamic => "Dynamic" }
);

const DYES: [(&str, u32); 16] = [
    ("white", 0xF9FFFE),
    ("orange", 0xF9801D),
    ("magenta", 0xC74EBD),
    ("light_blue", 0x3AB3DA),
    ("yellow", 0xFED83D),
    ("lime", 0x80C71F),
    ("pink", 0xF38BAA),
    ("gray", 0x474F52),
    ("light_gray", 0x9D9D97),
    ("cyan", 0x169C9C),
    ("purple", 0x8932B8),
    ("blue", 0x3C44AA),
    ("brown", 0x835432),
    ("green", 0x5E7C16),
    ("red", 0xB02E26),
    ("black", 0x1D1D21),
];
/// `MobEffectCategory.BENEFICIAL`.
const BENEFICIAL: [&str; 20] = [
    "speed", "haste", "strength", "instant_health", "jump_boost", "regeneration", "resistance", "fire_resistance",
    "water_breathing", "invisibility", "night_vision", "health_boost", "absorption", "saturation", "luck",
    "slow_falling", "conduit_power", "dolphins_grace", "hero_of_the_village", "breath_of_the_nautilus",
];
const ECHEST_COLOR: u32 = 0x003232;

struct Ctx {
    display_when: Setting<DisplayWhen>,
    keybind: Setting<Keybind>,
    open_contents: Setting<bool>,
    open_key: Setting<Keybind>,
    pause_in_creative: Setting<bool>,
    containers: Setting<bool>,
    compact: Setting<bool>,
    echests: Setting<bool>,
    maps: Setting<bool>,
    map_scale: Setting<f64>,
    books: Setting<bool>,
    banners: Setting<bool>,
    entities: Setting<bool>,
    bundles: Setting<bool>,
    food_info: Setting<bool>,
    byte_size: Setting<bool>,
    size_format: Setting<SortSize>,
    status_effects: Setting<bool>,
    /// Hide Flags: `tooltip` and `additional`.
    hidden: Setting<bool>,
    additional: Setting<bool>,
}

struct BetterTooltips {
    c: Rc<Ctx>,
    /// The stack whose tooltip was last asked for.
    hovered: Option<(ItemStack, std::time::Instant)>,
    spin: f32,
}

thread_local! {
    static CTX: RefCell<Option<Rc<Ctx>>> = const { RefCell::new(None) };
    static ECHEST: RefCell<Option<Vec<Option<ItemStack>>>> = const { RefCell::new(None) };
}

/// The items that can carry one of the pictures.
pub fn register_parts(r: &mut dyn mod_api::Registrar) {
    let mut ids: Vec<String> = [
        "chest", "trapped_chest", "barrel", "dispenser", "dropper", "hopper", "furnace", "blast_furnace", "smoker",
        "brewing_stand", "crafter", "chiseled_bookshelf", "decorated_pot", "ender_chest", "shulker_box", "shield",
        "pufferfish_bucket", "salmon_bucket", "cod_bucket", "tropical_fish_bucket", "axolotl_bucket", "tadpole_bucket",
        "sulfur_cube_bucket", "filled_map", "bundle", "writable_book", "written_book",
    ]
    .map(str::to_owned)
    .to_vec();
    for (dye, _) in DYES {
        ids.push(format!("{dye}_shulker_box"));
        ids.push(format!("{dye}_banner"));
        ids.push(format!("{dye}_bundle"));
    }
    for pattern in [
        "flower", "creeper", "skull", "mojang", "globe", "piglin", "flow", "guster", "field_masoned", "bordure_indented",
    ] {
        ids.push(format!("{pattern}_banner_pattern"));
    }
    for id in ids {
        let item = r.item_key(&format!("minecraft:{id}"));
        r.item_part(item, Pictures);
    }
}

/// `TooltipDataEvent`.
struct Pictures;

#[mod_api::horizon_part]
impl ItemPart for Pictures {
    fn tooltip_component(&self, host: &dyn ClientHost, event: &mut TooltipComponentEvent<'_>) -> Option<[f32; 2]> {
        let mut size = None;
        crate::modules::each_active(|m, b| {
            if size.is_none() {
                size = b.tooltip_component(m, host, event.stack);
            }
        });
        size
    }

    fn tooltip_component_draw(&self, host: &dyn ClientHost, event: &mut TooltipComponentDrawEvent<'_>) {
        let (stack, origin, size) = (event.stack, event.origin, event.size);
        crate::modules::each_active(|m, b| b.tooltip_component_draw(m, host, stack, origin, size, &mut *event.draw));
    }
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "better-tooltips", "Displays more useful tooltips for certain items."),
        BetterTooltips::new,
    );
}

impl BetterTooltips {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let previews = settings.group("Previews");
        let other = settings.group("Other");
        let flags = settings.group("Hide Flags");
        let display_when = g.add(DisplayWhen::setting("display-when", "When to display previews.", DisplayWhen::Keybind));
        let w = display_when.clone();
        let key = g.add(
            keybind("keybind", "The bind for keybind mode.", Keybind::key("key.keyboard.left.alt"))
                .visible(move || w.get() == DisplayWhen::Keybind),
        );
        let open_contents = g.add(boolean(
            "open-contents",
            "Opens a GUI window with the inventory of the storage block or book when you click the item.",
            true,
        ));
        let o = open_contents.clone();
        let open_key = g.add(
            keybind("keybind", "Key to open contents (containers, books, etc.) when pressed on items.", Keybind::key("key.mouse.middle"))
                .visible(move || o.get()),
        );
        let o = open_contents.clone();
        let pause_in_creative = g.add(
            boolean("pause-in-creative", "Pauses middle click open while the player is in creative mode.", true)
                .visible(move || o.get()),
        );
        let containers = previews.add(boolean("containers", "Shows a preview of a containers when hovering over it in an inventory.", true));
        let compact = previews.add(boolean("compact-shulker-tooltip", "Compacts the lines of the shulker tooltip.", true));
        let echests = previews.add(boolean("echests", "Shows a preview of your echest when hovering over it in an inventory.", true));
        let maps = previews.add(boolean("maps", "Shows a preview of a map when hovering over it in an inventory.", true));
        let m = maps.clone();
        let map_scale = previews.add(double("map-scale", "The scale of the map preview.", 1.0).min(0.001).slider_max(1).visible(move || m.get()));
        let books = previews.add(boolean("books", "Shows contents of a book when hovering over it in an inventory.", true));
        let banners = previews.add(boolean("banners", "Shows banners' patterns when hovering over it in an inventory. Also works with shields.", true));
        let entities = previews.add(boolean("entities-in-buckets", "Shows entities in buckets when hovering over it in an inventory.", true));
        let bundles = previews.add(boolean("bundles", "Shows a preview of bundle contents when hovering over it in an inventory.", true));
        let food_info = previews.add(boolean("food-info", "Shows hunger and saturation values for food items.", true));
        let byte_size = other.add(boolean("byte-size", "Displays an item's size in bytes in the tooltip.", true));
        let b = byte_size.clone();
        let size_format = other.add(
            SortSize::setting("byte-size-format", "The format by which to display the item's byte size.", SortSize::Dynamic)
                .visible(move || b.get()),
        );
        let status_effects = other.add(boolean("status-effects", "Adds list of status effects to tooltips of food items.", true));
        let hidden = flags.add(boolean("tooltip", "Show the tooltip when it's hidden.", false));
        let additional = flags.add(boolean(
            "tooltip-components",
            "Shows tooltip components when they're hidden - e.g. enchantments, attributes, lore, etc.",
            false,
        ));
        let c = Ctx {
            display_when,
            keybind: key,
            open_contents,
            open_key,
            pause_in_creative,
            containers,
            compact,
            echests,
            maps, map_scale,
            books,
            banners,
            entities,
            bundles,
            food_info,
            byte_size,
            size_format,
            status_effects,
            hidden,
            additional,
        };
        let c = Rc::new(c);
        CTX.set(Some(c.clone()));
        BetterTooltips { c, hovered: None, spin: 0.0 }
    }

    fn pressed(&self, host: &dyn ClientHost) -> bool {
        match self.c.display_when.get() {
            DisplayWhen::Always => true,
            DisplayWhen::Keybind => {
                let bind = self.c.keybind.get();
                bind.is_set() && host.is_key_down(&bind.key)
            }
        }
    }
}

fn path(host: &dyn ClientHost, stack: &ItemStack) -> String {
    let id = stack.item().id(host);
    id.strip_prefix("minecraft:").unwrap_or(&id).to_owned()
}

/// `ItemStack.get(component)`: the patch's value, else the item's default.
pub(crate) fn component(host: &dyn ClientHost, stack: &ItemStack, id: &str) -> Option<Tag> {
    if let Some(patch) = stack.components() {
        let patch = patch.as_nbt();
        if patch.contains_key(&format!("!{id}").as_str().into()) {
            return None;
        }
        if let Some(v) = patch.get(&id.into()) {
            return Some(v.clone());
        }
    }
    host.item_default_component(stack.item(), id)
}

pub(crate) fn field<'a>(c: &'a Compound, key: &str) -> Option<&'a Tag> {
    c.get(&key.into())
}

pub(crate) fn compound(t: &Tag) -> Option<&Compound> {
    match t {
        Tag::Compound(c) => Some(c),
        _ => None,
    }
}

fn list(t: &Tag) -> Vec<Tag> {
    match t {
        Tag::List(l) => l.iter().cloned().collect(),
        _ => Vec::new(),
    }
}

pub(crate) fn string(t: Option<&Tag>) -> Option<String> {
    match t {
        Some(Tag::String(s)) => Some(s.to_string_lossy().to_string()),
        _ => None,
    }
}

pub(crate) fn number(t: Option<&Tag>) -> Option<f64> {
    match t? {
        Tag::Byte(v) => Some(f64::from(*v)),
        Tag::Short(v) => Some(f64::from(*v)),
        Tag::Int(v) => Some(f64::from(*v)),
        Tag::Long(v) => Some(*v as f64),
        Tag::Float(v) => Some(f64::from(f32::from_bits(*v))),
        Tag::Double(v) => Some(f64::from_bits(*v)),
        _ => None,
    }
}

/// The bytes `Tag.write` puts out.
fn tag_size(t: &Tag) -> usize {
    match t {
        Tag::Byte(_) => 1,
        Tag::Short(_) => 2,
        Tag::Int(_) | Tag::Float(_) => 4,
        Tag::Long(_) | Tag::Double(_) => 8,
        Tag::ByteArray(a) => 4 + a.len(),
        Tag::String(s) => 2 + s.to_string_lossy().len(),
        Tag::List(l) => 5 + l.iter().map(tag_size).sum::<usize>(),
        Tag::Compound(c) => compound_size(c),
        Tag::IntArray(a) => 4 + 4 * a.len(),
        Tag::LongArray(a) => 4 + 8 * a.len(),
        _ => 0,
    }
}

fn compound_size(c: &Compound) -> usize {
    c.iter().map(|(k, v)| 3 + k.to_string_lossy().len() + tag_size(v)).sum::<usize>() + 1
}

fn style(color: Option<&str>, italic: bool) -> TextStyle {
    let mut style = TextStyle::default();
    style.color = color.map(str::to_owned);
    style.italic = italic.then_some(true);
    style
}

fn gray(text: impl Into<String>, color: &str) -> Text {
    Text::literal(text).with_style(style(Some(color), false))
}

/// `Utils.hasItems` and `getItemsInContainerItem`: the 27 slots of a container item.
pub(crate) fn contents(host: &dyn ClientHost, stack: &ItemStack) -> Option<Vec<Option<ItemStack>>> {
    let mut items: Vec<Option<ItemStack>> = vec![None; 27];
    if let Some(t) = component(host, stack, "minecraft:container") {
        for e in list(&t) {
            let Some(e) = compound(&e) else { continue };
            let slot = number(field(e, "slot")).unwrap_or(-1.0) as usize;
            let item = field(e, "item").and_then(compound).and_then(|c| ItemStack::from_nbt(host, c));
            if slot < 27 {
                items[slot] = item;
            }
        }
    }
    let mut any = items.iter().any(Option::is_some);
    if !any {
        let data = component(host, stack, "minecraft:block_entity_data")?;
        let saved = field(compound(&data)?, "Items")?;
        any = true;
        for e in list(saved) {
            let Some(e) = compound(&e) else { continue };
            let slot = number(field(e, "Slot")).unwrap_or(-1.0) as usize;
            if slot < 27 {
                items[slot] = ItemStack::from_nbt(host, e);
            }
        }
    }
    any.then_some(items)
}

/// `Utils.hasItems` or an ender chest: the 27 slots and `Utils.getShulkerColor`.
pub(crate) fn container_of(host: &dyn ClientHost, stack: &ItemStack) -> Option<(Vec<Option<ItemStack>>, crate::renderer::Color)> {
    let name = path(host, stack);
    let items = if name == "ender_chest" {
        ECHEST.with_borrow(|e| e.clone()).unwrap_or_else(|| vec![None; 27])
    } else {
        contents(host, stack)?
    };
    let c = shulker_color(&name) as i32;
    Some((items, crate::renderer::rgba(c >> 16 & 255, c >> 8 & 255, c & 255, 255)))
}

/// `Utils.getShulkerColor`.
fn shulker_color(name: &str) -> u32 {
    if name == "ender_chest" {
        return ECHEST_COLOR;
    }
    name.strip_suffix("_shulker_box")
        .and_then(|dye| DYES.iter().find(|d| d.0 == dye))
        .map_or(0xFFFFFF, |d| d.1)
}

fn duration(ticks: f64, rate: f64) -> String {
    if ticks < 0.0 {
        return "∞".into();
    }
    let seconds = (ticks / rate).floor() as i64;
    let (m, s) = (seconds / 60, seconds % 60);
    if m >= 60 {
        format!("{:02}:{:02}:{s:02}", m / 60, m % 60)
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// `getStatusText`.
fn status_text(id: &str, duration_ticks: f64, amplifier: i64, rate: f64) -> Text {
    let name = id.strip_prefix("minecraft:").unwrap_or(id);
    let key = format!("effect.{}", id.replace(':', "."));
    let color = if BENEFICIAL.contains(&name) { "blue" } else { "red" };
    let time = duration(duration_ticks, rate);
    let tail = if amplifier != 0 { format!(" {} ({time})", amplifier + 1) } else { format!(" ({time})") };
    Text::translate(key.clone(), vec![])
        .append(Text::literal(tail))
        .with_style(style(Some(color), false))
}

fn effect_line(e: &Tag, default_duration: f64, rate: f64) -> Option<Text> {
    let e = compound(e)?;
    let id = string(field(e, "id"))?;
    Some(status_text(
        &id,
        number(field(e, "duration")).unwrap_or(default_duration),
        number(field(e, "amplifier")).unwrap_or(0.0) as i64,
        rate,
    ))
}

/// The pages of a book (`Filterable.get(false)`).
fn book_pages(host: &dyn ClientHost, stack: &ItemStack) -> Vec<Text> {
    let writable = component(host, stack, "minecraft:writable_book_content");
    let plain = writable.is_some();
    let Some(content) = writable.or_else(|| component(host, stack, "minecraft:written_book_content")) else { return Vec::new() };
    let pages = compound(&content).and_then(|c| field(c, "pages")).map(list).unwrap_or_default();
    let page = |t: &Tag| {
        let raw = compound(t).and_then(|c| field(c, "raw")).unwrap_or(t);
        match raw {
            Tag::String(s) => Text::literal(s.to_string_lossy().to_string()),
            _ if plain => Text::literal(""),
            t => host.text_from_nbt(t).ok().flatten().unwrap_or_else(|| Text::literal("")),
        }
    };
    pages.iter().map(page).collect()
}

/// The dye colour and the (pattern, colour) layers a banner, pattern item or shield shows.
fn banner(host: &dyn ClientHost, stack: &ItemStack, name: &str) -> Option<(u32, Vec<(String, u32)>)> {
    let dye = |n: &str| DYES.iter().find(|d| d.0 == n).map_or(0xFFFFFF, |d| d.1);
    let layers = || -> Vec<(String, u32)> {
        component(host, stack, "minecraft:banner_patterns")
            .map(|t| list(&t))
            .unwrap_or_default()
            .iter()
            .filter_map(|l| {
                let l = compound(l)?;
                let pattern = match field(l, "pattern")? {
                    Tag::Compound(c) => string(field(c, "asset_id"))?,
                    t => string(Some(t))?,
                };
                Some((pattern, dye(&string(field(l, "color"))?)))
            })
            .collect()
    };
    if let Some(color) = name.strip_suffix("_banner") {
        return Some((dye(color), layers()));
    }
    if name.ends_with("_banner_pattern") {
        // the pattern the item provides, white on gray
        let provided = string(component(host, stack, "minecraft:provides_banner_patterns").as_ref());
        let pattern = provided.map(|p| match p.trim_start_matches('#').rsplit('/').next().unwrap_or_default() {
            "field_masoned" => "bricks".to_owned(),
            "bordure_indented" => "curly_border".to_owned(),
            p => p.to_owned(),
        });
        return Some((dye("gray"), pattern.map(|p| vec![(p, 0xFFFFFF)]).unwrap_or_default()));
    }
    if name == "shield" {
        let layers = layers();
        if layers.is_empty() {
            return None;
        }
        let base = string(component(host, stack, "minecraft:base_color").as_ref()).unwrap_or_else(|| "white".into());
        return Some((dye(&base), layers));
    }
    None
}

/// `MobBucketItem`: the kind of mob in it.
fn mob_bucket(name: &str) -> Option<&str> {
    let kind = name.strip_suffix("_bucket")?;
    matches!(kind, "pufferfish" | "salmon" | "cod" | "tropical_fish" | "axolotl" | "tadpole" | "sulfur_cube").then_some(kind)
}

/// The mob in a bucket and its saved fields.
fn bucket(host: &dyn ClientHost, stack: &ItemStack, name: &str) -> Option<(String, Compound)> {
    let kind = mob_bucket(name)?;
    let data = component(host, stack, "minecraft:bucket_entity_data")?;
    let mut data = compound(&data)?.clone();
    // `applyComponentsFromItemStack`: the look comes from the bucket's own components
    let own = |id: &str| string(component(host, stack, &format!("minecraft:{id}")).as_ref()).map(|s| s.trim_start_matches("minecraft:").to_owned());
    match kind {
        "axolotl" => {
            if let Some(i) = own("axolotl/variant").and_then(|v| ["lucy", "wild", "gold", "cyan", "blue"].iter().position(|n| *n == v)) {
                data.insert("Variant".into(), Tag::Int(i as i32));
            }
        }
        "salmon" => {
            if let Some(size) = own("salmon/size") {
                data.insert("type".into(), Tag::String(size.as_str().into()));
            }
        }
        "tropical_fish" => {
            let dye = |id: &str| own(id).and_then(|v| DYE_IDS.iter().position(|d| *d == v)).unwrap_or(0) as i32;
            let pattern = own("tropical_fish/pattern").unwrap_or_default();
            let variant = tropical_variant(&pattern, dye("tropical_fish/base_color"), dye("tropical_fish/pattern_color"));
            data.insert("Variant".into(), Tag::Int(variant));
        }
        _ => {}
    }
    Some((format!("minecraft:{kind}"), data))
}

/// `DyeColor.getId` order.
const DYE_IDS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue",
    "brown", "green", "red", "black",
];

/// `TropicalFish.Variant.getPackedId`.
fn tropical_variant(pattern: &str, base: i32, pattern_color: i32) -> i32 {
    const SMALL: [&str; 6] = ["kob", "sunstreak", "snooper", "dasher", "brinely", "spotty"];
    const LARGE: [&str; 6] = ["flopper", "stripey", "glitter", "blockfish", "betty", "clayfish"];
    let at = |l: &[&str]| l.iter().position(|p| *p == pattern).map(|i| (i as i32) << 8);
    let shape = at(&SMALL).or_else(|| at(&LARGE).map(|i| i | 1)).unwrap_or(0);
    shape | base << 16 | pattern_color << 24
}

enum Preview {
    Items(Vec<Option<ItemStack>>, u32),
    Banner(u32, Vec<(String, u32)>),
    Mob(String, Compound),
    Map(i32),
    /// The first page with the page count behind it.
    Book(Text),
    Bundle(Vec<ItemStack>, f64),
}

/// `BundleContents.items` of a stack.
fn bundle_items(host: &dyn ClientHost, stack: &ItemStack) -> Vec<ItemStack> {
    let items = component(host, stack, "minecraft:bundle_contents").map(|t| list(&t)).unwrap_or_default();
    items.iter().filter_map(|t| ItemStack::from_nbt(host, compound(t)?)).collect()
}

/// `BundleContents.weight()`: 1 is full.
fn bundle_weight(host: &dyn ClientHost, items: &[ItemStack]) -> f64 {
    let one = |s: &ItemStack| {
        if path(host, s).ends_with("bundle") {
            return bundle_weight(host, &bundle_items(host, s)) + 1.0 / 16.0;
        }
        if component(host, s, "minecraft:bees").is_some_and(|b| !list(&b).is_empty()) {
            return 1.0;
        }
        1.0 / number(component(host, s, "minecraft:max_stack_size").as_ref()).unwrap_or(1.0).max(1.0)
    };
    items.iter().map(|s| one(s) * f64::from(s.count())).sum()
}

/// `BundleTooltipComponent`'s progress bar: its filled width, whether it is full, and its label.
fn bundle_bar(weight: f64) -> (i32, bool, String) {
    // the fractions of vanilla are exact
    let full = weight >= 1.0 - 1.0e-9;
    let filled = ((weight * 94.0 + 1.0e-9) as i32).clamp(0, 94);
    (filled, full, format!("{}%", crate::utils::fixed(f64::from(weight as f32 * 100.0), 2)))
}

impl BetterTooltips {
    fn preview(&self, host: &dyn ClientHost, stack: &ItemStack) -> Option<Preview> {
        if !self.pressed(host) {
            return None;
        }
        let name = path(host, stack);
        if self.c.containers.get() {
            if let Some(items) = contents(host, stack) {
                return Some(Preview::Items(items, shulker_color(&name)));
            }
        }
        if name == "ender_chest" && self.c.echests.get() {
            return ECHEST.with_borrow(|e| e.clone()).map(|items| Preview::Items(items, ECHEST_COLOR));
        }
        if name == "filled_map" && self.c.maps.get() {
            return crate::hud::map::map_id(Some(stack)).map(Preview::Map);
        }
        if matches!(name.as_str(), "writable_book" | "written_book") && self.c.books.get() {
            let pages = book_pages(host, stack);
            let count = gray(format!(" ({} pages)", pages.len()), "gray");
            return Some(Preview::Book(pages.into_iter().next()?.append(count)));
        }
        if name.ends_with("bundle") && self.c.bundles.get() {
            let items = bundle_items(host, stack);
            let weight = bundle_weight(host, &items);
            return (!items.is_empty()).then_some(Preview::Bundle(items, weight));
        }
        if self.c.banners.get() {
            if let Some((color, layers)) = banner(host, stack, &name) {
                return Some(Preview::Banner(color, layers));
            }
        }
        if self.c.entities.get() {
            if let Some((kind, data)) = bucket(host, stack, &name) {
                return Some(Preview::Mob(kind, data));
            }
        }
        None
    }

    /// `ItemContainerContentsMixin`: the container's own lines, hidden or compacted.
    fn container_lines(&self, host: &dyn ClientHost, stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
        let hide = self.c.containers.get() && self.pressed(host);
        if !hide && !self.c.compact.get() {
            return;
        }
        let Some(items) = contents(host, stack) else { return };
        let stacks: Vec<&ItemStack> = items.iter().flatten().collect();
        let name_of = |s: &ItemStack| host.hover_name_text(s).unwrap_or_else(|_| Text::literal(host.hover_name(s)));
        // Horizon writes "count x name" where the language file has "name x count": take either
        let mut vanilla: Vec<[String; 2]> = stacks
            .iter()
            .take(5)
            .map(|s| {
                let (name, count) = (host.hover_name(s), s.count());
                [format!("{count} x {name}"), format!("{name} x{count}")]
            })
            .collect();
        if stacks.len() > 5 {
            let n = (stacks.len() - 5).to_string();
            vanilla.push([format!("and {n} more..."), format!("And {n} more...")]);
        }
        let mut at = None;
        let mut i = 0;
        lines.retain(|(line, _)| {
            let plain = line.plain();
            let found = vanilla.iter().position(|v| v.contains(&plain));
            if let Some(f) = found {
                vanilla.remove(f);
                at.get_or_insert(i);
            } else {
                i += 1;
            }
            found.is_none()
        });
        let Some(mut at) = at else { return };
        if hide {
            return;
        }
        let mut counts: Vec<(mod_api::ItemKey, u32)> = Vec::new();
        for s in &stacks {
            match counts.iter_mut().find(|c| c.0 == s.item()) {
                Some(c) => c.1 += s.count(),
                None => counts.push((s.item(), s.count())),
            }
        }
        counts.sort_by_key(|c| std::cmp::Reverse(c.1));
        for &(item, count) in counts.iter().take(5) {
            let Some(plain) = ItemStack::new(item, 1) else { continue };
            let line = name_of(&plain).append(gray(format!(" x{count}"), "gray"));
            lines.insert(at, (line, u32::MAX));
            at += 1;
        }
        if counts.len() > 5 {
            let more = Text::translate("item.container.more_items", vec![Text::literal((counts.len() - 5).to_string())])
                .with_style(style(None, true));
            lines.insert(at, (more, u32::MAX));
        }
    }

    /// `appendTooltip` without the container's lines.
    fn append(&self, host: &dyn ClientHost, stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
        let name = path(host, stack);
        // the lines of a stack that hides its tooltip: only the preview's, unless `tooltip` is on
        if !self.c.hidden.get() && lines.is_empty() {
            return self.append_preview_text(host, stack, &name, lines, false);
        }
        // `appendStart`: each goes right under the name, so the last one added comes first
        let mut start: Vec<Text> = Vec::new();
        if self.c.status_effects.get() {
            let rate = host.tick_rate().map_or(20.0, |t| f64::from(t.tick_rate));
            if name == "suspicious_stew" {
                let effects = component(host, stack, "minecraft:suspicious_stew_effects").map(|t| list(&t)).unwrap_or_default();
                start.extend(effects.iter().filter_map(|e| effect_line(e, 160.0, rate)));
            } else if let Some(c) = component(host, stack, "minecraft:consumable") {
                let apply = compound(&c).and_then(|c| field(c, "on_consume_effects")).map(list).unwrap_or_default();
                for a in &apply {
                    let Some(a) = compound(a) else { continue };
                    if string(field(a, "type")).is_some_and(|t| t.ends_with("apply_effects")) {
                        let effects = field(a, "effects").map(list).unwrap_or_default();
                        start.extend(effects.iter().filter_map(|e| effect_line(e, 0.0, rate)));
                    }
                }
            }
        }
        if self.c.food_info.get() {
            if let Some(food) = component(host, stack, "minecraft:food") {
                if let Some(f) = compound(&food) {
                    let nutrition = number(field(f, "nutrition")).unwrap_or(0.0) as i64;
                    let saturation = number(field(f, "saturation")).unwrap_or(0.0);
                    start.push(gray(format!("🍖 {nutrition} (💛 {saturation:.1})"), "gray"));
                }
            }
        }
        start.reverse();
        if name == "ender_chest" && self.c.echests.get() && self.pressed(host) && ECHEST.with_borrow(Option::is_none) {
            start.insert(0, gray("Unknown inventory.", "dark_red"));
        }
        let at = lines.len().min(1);
        for (i, line) in start.into_iter().enumerate() {
            lines.insert(at + i, (line, u32::MAX));
        }
        if self.c.byte_size.get() {
            let line = match WHOLE.with_borrow(Clone::clone).as_ref().unwrap_or(stack).to_nbt(host) {
                Some(nbt) => {
                    let n = compound_size(&nbt);
                    let count = match self.c.size_format.get() {
                        SortSize::Bytes => format!("{n} bytes"),
                        SortSize::Kilobytes => format!("{:.2} kB", n as f32 / 1024.0),
                        SortSize::Megabytes => format!("{:.4} MB", n as f32 / 1048576.0),
                        SortSize::Dynamic if n >= 1048576 => format!("{:.2} MB", n as f32 / 1048576.0),
                        SortSize::Dynamic if n >= 1024 => format!("{:.2} kB", n as f32 / 1024.0),
                        SortSize::Dynamic => format!("{n} bytes"),
                    };
                    gray(count, "dark_gray")
                }
                None => gray("Error getting bytes.", "red"),
            };
            lines.push((line, u32::MAX));
        }
        self.append_preview_text(host, stack, &name, lines, true);
    }

    /// `appendPreviewTooltipText`.
    fn append_preview_text(&self, host: &dyn ClientHost, stack: &ItemStack, name: &str, lines: &mut Vec<(Text, u32)>, spacer: bool) {
        let previewable = self.c.containers.get() && contents(host, stack).is_some()
            || name == "ender_chest" && self.c.echests.get()
            || name == "filled_map" && self.c.maps.get()
            || matches!(name, "writable_book" | "written_book") && self.c.books.get()
            || mob_bucket(name).is_some() && self.c.entities.get()
            || name.ends_with("bundle") && self.c.bundles.get()
            || (name.ends_with("_banner") || name.ends_with("_banner_pattern") || name == "shield") && self.c.banners.get();
        if previewable && !self.pressed(host) {
            if spacer {
                lines.push((Text::literal(""), u32::MAX));
            }
            let key = self.c.keybind.get().to_string();
            let line = Text::literal("Hold ").append(gray(key, "yellow")).append(Text::literal(" to preview"));
            lines.push((line, u32::MAX));
        }
    }
}

impl Behaviour for BetterTooltips {
    fn item_tooltip(&mut self, _: &Module, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        self.hovered = Some((event.stack.clone(), std::time::Instant::now()));
        self.container_lines(host, event.stack, event.lines);
        self.append(host, event.stack, event.lines);
    }

    fn hidden_tooltip(&mut self, host: &dyn ClientHost, stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
        self.hovered = Some((stack.clone(), std::time::Instant::now()));
        self.append(host, stack, lines);
    }

    fn tooltip_component(&mut self, _: &Module, host: &dyn ClientHost, stack: &ItemStack) -> Option<[f32; 2]> {
        Some(match self.preview(host, stack)? {
            Preview::Items(..) => [176.0, 67.0],
            Preview::Banner(..) => [40.0, 80.0],
            Preview::Mob(..) => [64.0, 48.0],
            Preview::Map(id) => {
                crate::hud::map::update_picture(host, id);
                let size = (144.0 * self.c.map_scale.get()) as i32 as f32;
                [size, size + 2.0]
            }
            Preview::Book(_) => [112.0, 134.0],
            Preview::Bundle(items, _) => [208.0, 33.0 + items.len().div_ceil(8) as f32 * 24.0],
        })
    }

    fn tooltip_component_draw(&mut self, _: &Module, host: &dyn ClientHost, stack: &ItemStack, origin: [f32; 2], size: [f32; 2], draw: &mut dyn DrawContext) {
        let Some(preview) = self.preview(host, stack) else { return };
        let [x, y] = origin;
        let texture = |draw: &mut dyn DrawContext, id: &str, r: [i32; 4], uv: [f32; 2], src: [i32; 2], tex: [i32; 2], color: u32| {
            use mod_api::client::hud_layout::GuiDraw;
            let Ok(id) = Identifier::parse(id) else { return };
            let op = GuiDraw::Texture { id, x: r[0], y: r[1], w: r[2], h: r[3], uv, src, tex, color };
            if let Err(e) = draw.gui_paint_checked(&[op]) {
                eprintln!("[meteor-client] tooltip paint refused: {e:?}");
            }
        };
        match preview {
            Preview::Items(items, color) => {
                use crate::hud::inventory::{CONTAINER, CONTAINER_STRIPS};
                for [down, from, height] in CONTAINER_STRIPS {
                    let r = [x as i32, y as i32 + down, 176, height];
                    texture(draw, CONTAINER, r, [0.0, from as f32], [176, height], [256, 256], 0xFF00_0000 | color);
                }
                for (i, item) in items.iter().enumerate() {
                    if let Some(item) = item {
                        let at = [x + 8.0 + (i % 9) as f32 * 18.0, y + 7.0 + (i / 9) as f32 * 18.0];
                        draw.gui_draw_item_with(item, at, None);
                    }
                }
            }
            Preview::Banner(color, layers) => {
                // the flag's front face of each layer's sheet, twice its size
                let r = [x as i32, y as i32, 40, 80];
                let mut sheet = |id: &str, color: u32| texture(draw, id, r, [1.0, 1.0], [20, 40], [64, 64], 0xFF00_0000 | color);
                sheet("minecraft:textures/entity/banner/banner_base.png", 0xFFFFFF);
                sheet("minecraft:textures/entity/banner/base.png", color);
                for (pattern, color) in layers {
                    let (ns, p) = pattern.split_once(':').unwrap_or(("minecraft", &pattern));
                    sheet(&format!("{ns}:textures/entity/banner/{p}.png"), color);
                }
            }
            Preview::Map(id) => {
                let scale = self.c.map_scale.get();
                let size = (144.0 * scale) as i32;
                let r = [x as i32, y as i32, size, size];
                texture(draw, "minecraft:textures/map/map_background.png", r, [0.0; 2], [size; 2], [size; 2], u32::MAX);
                if crate::hud::map::update_picture(host, id) {
                    let gs = crate::gui::gui_scale(host);
                    let at = [x, y].map(|v| (f64::from(v) + 8.0 * scale) * gs);
                    let mut r = Renderer::new();
                    crate::hud::map::draw(&mut r, id, at[0], at[1], scale * gs);
                    r.finish(draw, host, gs);
                }
            }
            Preview::Book(page) => {
                texture(draw, "minecraft:textures/gui/book.png", [x as i32 - 10, y as i32, 128, 128], [0.0; 2], [128; 2], [179; 2], u32::MAX);
                let gs = crate::gui::gui_scale(host);
                let mut r = Renderer::new();
                for (i, line) in host.text_split(&page, 112).unwrap_or_default().into_iter().enumerate() {
                    let at = [x + 16.0, y + 12.0 + 0.7 * 8.0 * i as f32].map(|v| f64::from(v) * gs);
                    r.vanilla_text(line, at[0], at[1], 0.7 * gs, 0xFF00_0000);
                }
                r.finish(draw, host, gs);
            }
            Preview::Bundle(items, weight) => {
                use mod_api::client::hud_layout::GuiDraw;
                let paint = |draw: &mut dyn DrawContext, op: GuiDraw| {
                    if let Err(e) = draw.gui_paint_checked(&[op]) {
                        eprintln!("[meteor-client] tooltip paint refused: {e:?}");
                    }
                };
                let sprite = |name: &str, [x, y, w, h]: [i32; 4]| {
                    let sprite = format!("minecraft:container/bundle/{name}").into();
                    GuiDraw::Sprite { sprite, x, y, w, h, region: None, color: u32::MAX, blend: mod_api::client::hud_layout::Blend::Textured }
                };
                let (x, y) = (x as i32, y as i32);
                for (i, item) in items.iter().enumerate() {
                    let i = i as i32;
                    let at = [x + 8 + i % 8 * 24, y + 8 + i / 8 * 24];
                    // Java draws the slot twice
                    for _ in 0..2 {
                        paint(draw, sprite("slot_background", [at[0], at[1], 24, 24]));
                    }
                    draw.gui_draw_item_with(item, at.map(|v| v as f32 + 4.0), None);
                }
                let (filled, full, label) = bundle_bar(weight);
                let height = 33 + items.len().div_ceil(8) as i32 * 24;
                let bar = [x + 57, y + height - 17];
                let mut slice = |name: &str, [x, y, w, h]: [i32; 4]| {
                    draw.gui_nine_slice(&format!("gui/sprites/container/bundle/{name}"), [x as f32, y as f32, w as f32, h as f32], u32::MAX);
                };
                if filled > 0 {
                    let name = if full { "bundle_progressbar_full" } else { "bundle_progressbar_fill" };
                    slice(name, [bar[0] + 1, bar[1], filled, 13]);
                }
                slice("bundle_progressbar_border", [bar[0], bar[1], 94, 13]);
                let label = if full { crate::utils::names::translated(host, "item.minecraft.bundle.full") } else { label };
                let left = bar[0] + 47 - crate::gui::vanilla_width(&label) as i32 / 2;
                paint(draw, GuiDraw::Text { text: Text::literal(label), x: left, y: bar[1] + 3, color: u32::MAX, shadow: true });
            }
            Preview::Mob(kind, data) => {
                let height = host.entity_type_dimensions(&kind).map_or(0.5, |d| d.height);
                let x = x + (size[0] - 64.0) / 2.0;
                let y = y + 4.0;
                let mut nbt = data;
                // `setInWater(true)`: a fish lies on its side out of water
                nbt.insert("Air".into(), Tag::Short(300));
                let view = GuiEntityView::new(
                    [x, y, x + 64.0, y + 48.0],
                    40.0,
                    0.1 - height / 2.0,
                    GuiEntityLook::Turned { yaw: self.spin - 180.0, pitch: 0.0 },
                );
                let _ = draw.entity(&GuiEntity::with_data(kind, nbt), view);
                self.spin = (self.spin + 3.0 * draw.game_time_delta_ticks()) % 360.0;
            }
        }
    }

    fn screen_press(&mut self, _: &Module, host: &dyn ClientHost, key: &str) -> bool {
        if crate::screen_id(host).is_none() || !self.c.should_open(host, key, crate::modules::screen_modifiers()) {
            return false;
        }
        // with an item on the cursor the press is the slot's
        if host.screen_menu().is_some_and(|m| m.carried(host).flatten().is_some()) {
            return false;
        }
        let Some((stack, when)) = &self.hovered else { return false };
        // the tooltip of the slot under the cursor was drawn this frame
        if when.elapsed().as_millis() > 100 {
            return false;
        }
        open_content(host, &self.c, stack)
    }
}

impl Ctx {
    /// `openContents()` and `shouldOpenContents(input)`.
    fn should_open(&self, host: &dyn ClientHost, key: &str, modifiers: u32) -> bool {
        crate::modules::is_active("better-tooltips")
            && self.open_contents.get()
            && !(self.pause_in_creative.get() && crate::interact::is_creative(host))
            && self.open_key.get().matches(key, modifiers)
    }
}

thread_local! {
    /// The stack as it is while the game builds the lines of one without its hidden components.
    static WHOLE: RefCell<Option<ItemStack>> = const { RefCell::new(None) };
    /// A book to open once the screen before it is gone.
    static BOOK: RefCell<Option<ItemStack>> = const { RefCell::new(None) };
}

/// `TooltipDisplayMixin.modifyHiddenComponents`: whether hidden components show.
pub fn shows_hidden_components() -> bool {
    // the Java asks the setting only, not whether the module is on
    CTX.with_borrow(|c| c.as_ref().is_some_and(|c| c.additional.get()))
}

/// `TooltipDisplayMixin.modifyHideTooltip`: components show although the whole tooltip is hidden.
pub fn shows_hidden_tooltip() -> bool {
    CTX.with_borrow(|c| c.as_ref().is_some_and(|c| c.hidden.get()))
}

/// `TooltipDisplay.shows` with Meteor's two Hide Flags.
fn shows(hide_tooltip: bool, listed: bool) -> bool {
    !(hide_tooltip && !shows_hidden_tooltip()) && !(listed && !shows_hidden_components())
}

/// Whether a stack with this `tooltip_display` shows its bundle picture only because of the Hide Flags.
pub fn uncovers_bundle(hide_tooltip: bool, listed: bool) -> bool {
    (hide_tooltip || listed) && shows(hide_tooltip, listed)
}

/// `ClientBundleTooltip`, for the tooltips Meteor draws itself.
struct VanillaBundle {
    items: Vec<ItemStack>,
    weight: f64,
    description: Vec<Text>,
}

/// How many of a bundle's items the picture shows (`getNumberOfItemsToShow`).
fn bundle_shown(count: usize) -> usize {
    let available = if count > 12 { 11 } else { 12 };
    count.min(available - (4 - count % 4) % 4)
}

impl VanillaBundle {
    fn of(host: &dyn ClientHost, stack: &ItemStack) -> Option<Self> {
        if !path(host, stack).ends_with("bundle") {
            return None;
        }
        if let Some(display) = component(host, stack, "minecraft:tooltip_display") {
            let display = compound(&display)?.clone();
            let hide = number(field(&display, "hide_tooltip")).is_some_and(|v| v != 0.0);
            let listed = field(&display, "hidden_components").map(list).unwrap_or_default();
            if !shows(hide, listed.iter().any(|t| string(Some(t)).is_some_and(|s| s.trim_start_matches("minecraft:") == "bundle_contents"))) {
                return None;
            }
        }
        let items = bundle_items(host, stack);
        let description = if items.is_empty() {
            host.text_split(&Text::translate("item.minecraft.bundle.empty.description", vec![]), 96).unwrap_or_default()
        } else {
            Vec::new()
        };
        Some(VanillaBundle { weight: bundle_weight(host, &items), items, description })
    }
    /// The height of the grid, or of an empty bundle's description.
    fn above(&self) -> i32 {
        if self.items.is_empty() { self.description.len() as i32 * 9 } else { self.items.len().min(12).div_ceil(4) as i32 * 24 }
    }
    fn size(&self) -> [f32; 2] {
        [96.0, self.above() as f32 + 21.0]
    }
    fn draw(&self, host: &dyn ClientHost, [x, y]: [f32; 2], width: f32, draw: &mut dyn DrawContext) {
        use mod_api::client::hud_layout::GuiDraw;
        let text = |draw: &mut dyn DrawContext, text: Text, x: i32, y: i32, color: u32, shadow: bool| {
            if let Err(e) = draw.gui_paint_checked(&[GuiDraw::Text { text, x, y, color, shadow }]) {
                eprintln!("[meteor-client] tooltip paint refused: {e:?}");
            }
        };
        let slice = |draw: &mut dyn DrawContext, name: &str, [x, y, w, h]: [i32; 4]| {
            draw.gui_nine_slice(&format!("gui/sprites/container/bundle/{name}"), [x as f32, y as f32, w as f32, h as f32], u32::MAX);
        };
        let (x, y) = (x as i32 + ((width - 96.0) / 2.0).floor() as i32, y as i32);
        for (i, line) in self.description.iter().enumerate() {
            text(draw, line.clone(), x, y + i as i32 * 9, 0xFFAA_AAAA, false);
        }
        let bar = [x, y + self.above() + 4];
        // from the bottom right on, the last shown item first
        let shown = &self.items[..bundle_shown(self.items.len())];
        let hidden: u32 = self.items[shown.len()..].iter().map(ItemStack::count).sum();
        let cells = (0..self.above() / 24 * 4).map(|i| [x + 72 - i % 4 * 24, y + self.above() - 24 - i / 4 * 24]);
        let mut rest = shown.iter().rev();
        for (i, at) in if self.items.is_empty() { None } else { Some(cells) }.into_iter().flatten().enumerate() {
            if hidden > 0 && i == 0 {
                let label = format!("+{hidden}");
                text(draw, Text::literal(label.as_str()), at[0] + 12 - crate::gui::vanilla_width(&label) as i32 / 2, at[1] + 10, u32::MAX, true);
            } else if let Some(item) = rest.next() {
                slice(draw, "slot_background", [at[0], at[1], 24, 24]);
                draw.gui_draw_item_with(item, at.map(|v| v as f32 + 4.0), None);
            }
        }
        let (filled, full, _) = bundle_bar(self.weight);
        if filled > 0 {
            slice(draw, if full { "bundle_progressbar_full" } else { "bundle_progressbar_fill" }, [bar[0] + 1, bar[1], filled, 13]);
        }
        slice(draw, "bundle_progressbar_border", [bar[0], bar[1], 96, 13]);
        let label = match (self.items.is_empty(), full) {
            (true, _) => "item.minecraft.bundle.empty",
            (_, true) => "item.minecraft.bundle.full",
            _ => return,
        };
        let label = crate::utils::names::translated(host, label);
        text(draw, Text::literal(label.as_str()), bar[0] + 48 - crate::gui::vanilla_width(&label) as i32 / 2, bar[1] + 3, u32::MAX, true);
    }
}

pub fn set_whole(stack: Option<ItemStack>) {
    WHOLE.set(stack);
}

/// `appendTooltip` for a stack that hides its tooltip, which Horizon asks no mod about.
pub fn hidden_tooltip(host: &dyn ClientHost, stack: &ItemStack) -> Vec<(Text, u32)> {
    let mut lines = Vec::new();
    crate::modules::each_active(|_, b| b.hidden_tooltip(host, stack, &mut lines));
    lines
}

pub fn take_book() -> Option<ItemStack> {
    BOOK.with_borrow_mut(Option::take)
}

/// The game's own bundle picture goes where Meteor draws one.
pub fn one_bundle(elements: &mut Vec<mod_api::TooltipElement>) {
    use mod_api::{TooltipElement::Image, TooltipImageSource::*};
    if elements.iter().any(|e| matches!(e, Image(i) if matches!(i.source, ItemPart(_)))) {
        elements.retain(|e| !matches!(e, Image(i) if matches!(i.source, Bundle(_))));
    }
}

/// `openContent`.
fn open_content(host: &dyn ClientHost, c: &Rc<Ctx>, stack: &ItemStack) -> bool {
    let name = path(host, stack);
    if name.ends_with("bundle") {
        open_peek(c.clone(), stack.clone(), bundle_items(host, stack).into_iter().map(Some).collect(), true);
        return true;
    }
    if open_container(host, stack) {
        return true;
    }
    if matches!(name.as_str(), "writable_book" | "written_book") {
        let book = stack.clone();
        crate::gui::later(move |host| {
            host.close_screen();
            BOOK.set(Some(book));
        });
        return true;
    }
    false
}

/// `Utils.openContainer`: false for an item that holds nothing.
pub fn open_container(host: &dyn ClientHost, stack: &ItemStack) -> bool {
    let items = if path(host, stack) == "ender_chest" {
        Some(ECHEST.with_borrow(Clone::clone).unwrap_or_else(|| vec![None; 27]))
    } else {
        contents(host, stack)
    };
    let (Some(items), Some(c)) = (items, CTX.with_borrow(Clone::clone)) else { return false };
    open_peek(c, stack.clone(), items, false);
    true
}

/// `PeekScreen`, the shulker box screen over a container item's contents, and `ContainerInventoryScreen`,
/// bare slots over a bundle's.
struct Peek {
    base: Base,
    c: Rc<Ctx>,
    of: ItemStack,
    items: Vec<Option<ItemStack>>,
    bundle: bool,
    hovered: Option<ItemStack>,
}

fn open_peek(c: Rc<Ctx>, of: ItemStack, items: Vec<Option<ItemStack>>, bundle: bool) {
    let page = Page::Custom(Rc::new(move |_: &Theme, _| {
        Box::new(Peek { base: Base::default(), c: c.clone(), of: of.clone(), items: items.clone(), bundle, hovered: None }) as Box<dyn Widget>
    }));
    crate::gui::later(move |host| {
        // a mod screen can't open over a container: it closes first, as Peek's own close does
        if host.mod_screen() != Some(crate::ID) {
            host.close_screen();
        }
        crate::gui::open_instead(host, page);
    });
}

/// The slot column and row under the mouse, `ContainerInventoryScreen.getSelectedItem`: the index into the
/// container's items, or 100 and up for the player's rows.
fn bare_slot(mouse: [i32; 2], base: [i32; 2], rows: i32) -> Option<usize> {
    let [x, y] = mouse;
    if x < base[0] || (x - base[0]) / 18 > 8 {
        return None;
    }
    let (col, player_y) = ((x - base[0]) / 18, base[1] + rows * 18 + 20);
    if (base[1]..base[1] + rows * 18).contains(&y) {
        return Some(((y - base[1]) / 18 * 9 + col) as usize);
    }
    (player_y..player_y + 72).contains(&y).then(|| (100 + (y - player_y) / 18 * 9 + col) as usize)
}

impl Peek {
    /// `ContainerInventoryScreen.extractRenderState`.
    fn draw_bundle(&mut self, host: &dyn ClientHost, win: [f64; 2], r: &mut Renderer, mouse: [f64; 2]) {
        let gs = crate::gui::gui_scale(host);
        let screen = win.map(|v| (v / gs).ceil() as i32);
        let rows = (self.items.len().div_ceil(9) as i32).max(1);
        let left = (screen[0] - 176) / 2;
        let top = (screen[1] - (114 + rows * 18 + 20)) / 2;
        let base = [left + 8, top + 18];
        let player_y = base[1] + rows * 18 + 20;
        let at = |v: i32| f64::from(v) * gs;
        // `Screen.extractBackground` in a world
        r.blur();
        r.image("minecraft:textures/gui/inworld_menu_background.png", 0.0, 0.0, win[0], win[1], screen, [32, 32], u32::MAX);
        for row in 0..rows + 4 {
            let y = if row < rows { base[1] + row * 18 } else { player_y + (row - rows) * 18 };
            for col in 0..9 {
                r.gui_sprite("minecraft:container/slot", at(base[0] + col * 18), at(y), 18.0 * gs, 18.0 * gs);
            }
        }
        let player = host.local_inventory().unwrap_or_default();
        // rows 0 to 2 are the inventory, row 3 the hotbar
        let of_player = |i: usize| player.get(if i < 27 { i + 9 } else { i - 27 }).cloned().flatten();
        for (i, stack) in self.items.iter().enumerate() {
            let i = i as i32;
            if let Some(stack) = stack {
                r.stack(stack, at(base[0] + i % 9 * 18 + 1), at(base[1] + i / 9 * 18 + 1));
            }
        }
        for i in 0..36 {
            if let Some(stack) = of_player(i) {
                let i = i as i32;
                r.stack(&stack, at(base[0] + i % 9 * 18 + 1), at(player_y + i / 9 * 18 + 1));
            }
        }
        let title = host.hover_name_text(&self.of).unwrap_or_else(|_| Text::literal(host.hover_name(&self.of)));
        r.vanilla_text(title, at(left + 8), at(top + 6), gs, 0xFF40_4040);
        r.vanilla_text(Text::translate("container.inventory", vec![]), at(left + 8), at(top + 18 + rows * 18 + 10), gs, 0xFF40_4040);
        self.hovered = match bare_slot(mouse.map(|v| (v / gs).floor() as i32), base, rows) {
            Some(i) if i >= 100 => of_player(i - 100),
            Some(i) => self.items.get(i).cloned().flatten(),
            None => None,
        };
    }

    fn draw_box(&mut self, host: &dyn ClientHost, win: [f64; 2], r: &mut Renderer, mouse: [f64; 2]) {
        let gs = crate::gui::gui_scale(host);
        let name = path(host, &self.of);
        let left = ((win[0] / gs).floor() - 176.0) / 2.0;
        let top = ((win[1] / gs).floor() - 167.0) / 2.0;
        let (left, top) = (left.floor() * gs, top.floor() * gs);
        let color = 0xFF00_0000 | shulker_color(&name);
        // `renderTransparentBackground`
        let [above, below] = [Col::rgba(16, 16, 16, 192), Col::rgba(16, 16, 16, 208)];
        r.quad4(0.0, 0.0, win[0], win[1], [above, above, below, below]);
        r.image("minecraft:textures/gui/container/shulker_box.png", left, top, 176.0 * gs, 167.0 * gs, [176, 167], [256, 256], color);
        let title = host.hover_name_text(&self.of).unwrap_or_else(|_| Text::literal(host.hover_name(&self.of)));
        r.vanilla_text(title, left + 8.0 * gs, top + 6.0 * gs, gs, 0xFF40_4040);
        r.vanilla_text(Text::translate("container.inventory", vec![]), left + 8.0 * gs, top + 73.0 * gs, gs, 0xFF40_4040);
        let player = host.local_inventory().unwrap_or_default();
        self.hovered = None;
        for i in 0..63 {
            let (col, y) = match i {
                0..27 => (i % 9, 18 + (i / 9) * 18),
                27..54 => ((i - 27) % 9, 84 + ((i - 27) / 9) * 18),
                _ => ((i - 54) % 9, 142),
            };
            let stack = match i {
                0..27 => self.items.get(i).cloned().flatten(),
                27..54 => player.get(i - 27 + 9).cloned().flatten(),
                _ => player.get(i - 54).cloned().flatten(),
            };
            let (x, y) = (left + (8 + col * 18) as f64 * gs, top + y as f64 * gs);
            let over = mouse[0] >= x - gs && mouse[0] < x + 17.0 * gs && mouse[1] >= y - gs && mouse[1] < y + 17.0 * gs;
            let mut light = |r: &mut Renderer, side: &str| {
                if over {
                    let id = format!("minecraft:container/slot_highlight_{side}");
                    r.gui_sprite(&id, x - 4.0 * gs, y - 4.0 * gs, 24.0 * gs, 24.0 * gs);
                }
            };
            light(r, "back");
            if let Some(stack) = &stack {
                r.stack(stack, x, y);
            }
            light(r, "front");
            if over {
                self.hovered = stack;
            }
        }
    }

    fn open_hovered(&mut self, cx: &mut Cx, key: &str) -> bool {
        self.c.should_open(cx.host, key, cx.mods)
            && self.hovered.as_ref().is_some_and(|stack| open_content(cx.host, &self.c, stack))
    }
}

impl Widget for Peek {
    base_impl!();

    fn size(&mut self, _: &Theme) {}

    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, mouse: [f64; 2], _: f64) {
        if self.bundle {
            self.draw_bundle(cx.host, cx.win, r, mouse);
        } else {
            self.draw_box(cx.host, cx.win, r, mouse);
        }
        if let Some(stack) = &self.hovered {
            r.stack_tooltip(stack, mouse[0], mouse[1]);
        }
    }

    fn on_pressed(&mut self, cx: &mut Cx, e: &crate::gui::widget::Ev, _: bool) -> bool {
        let key = crate::mouse_key(e.button);
        self.open_hovered(cx, &key);
        true
    }

    fn key_pressed(&mut self, cx: &mut Cx, key: &str, _: bool) -> bool {
        if self.open_hovered(cx, key) {
            return true;
        }
        let inventory = || cx.host.all_keybinds().iter().any(|k| k.id == "key.inventory" && k.key == key);
        if key == "key.keyboard.escape" || inventory() {
            cx.later(crate::gui::back);
        }
        true
    }
}

/// `setTooltipForNextFrame(font, getTooltipFromItem(stack), stack.getTooltipImage(), x, y)`, in GUI pixels.
pub fn draw_stack_tooltip(draw: &mut dyn DrawContext, host: &dyn ClientHost, stack: &ItemStack, mouse: [f32; 2]) {
    use mod_api::TooltipElement;
    use mod_api::client::hud_layout::GuiDraw;
    let advanced = host.gui_options().advanced_item_tooltips;
    let lines = mod_api::ItemResource::of(stack).tooltip(host, advanced, false).unwrap_or_default();
    let mut parts: Vec<(Option<(Text, u32)>, [f32; 2])> = lines
        .into_iter()
        .filter_map(|e| match e {
            TooltipElement::Text(t, c) => {
                let width = host.text_width(&t).unwrap_or(0) as f32;
                Some((Some((t, c)), [width, 10.0]))
            }
            TooltipElement::Image(_) => None,
        })
        .collect();
    if parts.is_empty() {
        return;
    }
    let mut picture = None;
    crate::modules::each_active(|m, b| picture = picture.or_else(|| b.tooltip_component(m, host, stack)));
    let vanilla = if picture.is_none() { VanillaBundle::of(host, stack) } else { None };
    if let Some(size) = picture.or(vanilla.as_ref().map(VanillaBundle::size)) {
        parts.insert(1, (None, size));
    }
    let w = parts.iter().map(|p| p.1[0]).fold(0.0, f32::max);
    let h = parts.iter().map(|p| p.1[1]).sum::<f32>() - if parts.len() == 1 { 2.0 } else { 0.0 };
    let gs = crate::gui::gui_scale(host);
    let screen = host.window_size().map_or([640.0, 360.0], |s| s.map(|v| (f64::from(v) / gs).ceil() as f32));
    let [x, y] = tooltip_place(mouse, screen, [w, h]);
    for side in ["background", "frame"] {
        draw.gui_nine_slice(&format!("gui/sprites/tooltip/{side}"), [x - 12.0, y - 12.0, w + 24.0, h + 24.0], u32::MAX);
    }
    let mut top = y;
    for (i, (text, size)) in parts.into_iter().enumerate() {
        match text {
            Some((text, color)) => {
                let [r, g, b, a] = color.to_le_bytes();
                let color = u32::from_be_bytes([a, r, g, b]);
                let op = GuiDraw::Text { text, x: x as i32, y: top as i32, color, shadow: true };
                if let Err(e) = draw.gui_paint_checked(&[op]) {
                    eprintln!("[meteor-client] tooltip paint refused: {e:?}");
                }
            }
            None => match &vanilla {
                Some(bundle) => bundle.draw(host, [x, top], w, draw),
                None => crate::modules::each_active(|m, b| b.tooltip_component_draw(m, host, stack, [x, top], [w, h], &mut *draw)),
            },
        }
        top += size[1] + if i == 0 { 2.0 } else { 0.0 };
    }
}

/// `DefaultTooltipPositioner`.
fn tooltip_place([x, y]: [f32; 2], screen: [f32; 2], [w, h]: [f32; 2]) -> [f32; 2] {
    let (mut x, mut y) = (x.floor() + 12.0, y.floor() - 12.0);
    if x + w > screen[0] {
        x = (x - 24.0 - w).max(4.0);
    }
    if y + h + 3.0 > screen[1] {
        y = screen[1] - h - 3.0;
    }
    [x, y]
}

thread_local! {
    static ECHEST_CLICK: std::cell::Cell<Option<[i32; 3]>> = const { std::cell::Cell::new(None) };
    static ECHEST_STATE: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    static ECHEST_PENDING: RefCell<Option<Vec<Option<ItemStack>>>> = const { RefCell::new(None) };
}

/// `EChestMemory.onBlockActivate`: a block was used.
pub fn echest_clicked(pos: [i32; 3]) {
    ECHEST_CLICK.set(Some(pos));
}

/// `EChestMemory`: what the chest held when its screen closes, whether or not this module is on.
/// Called once a tick.
pub fn echest_tick(host: &dyn ClientHost) {
    if host.client_session().client_level().is_none() {
        ECHEST.set(None);
        ECHEST_STATE.set(0);
        return;
    }
    if let Some(pos) = ECHEST_CLICK.take() {
        let ender = host
            .client_session()
            .client_level()
            .and_then(|l| l.block(host, pos))
            .is_some_and(|b| b.id(host) == "minecraft:ender_chest");
        if ender && ECHEST_STATE.get() == 0 {
            ECHEST_STATE.set(1);
        }
    }
    if ECHEST_STATE.get() == 0 {
        return;
    }
    match host.current_screen().and_then(|_| host.screen_menu()) {
        Some(menu) => {
            let items = (0..27).map(|i| menu.slot(host, i).flatten()).collect();
            ECHEST_PENDING.set(Some(items));
            ECHEST_STATE.set(2);
        }
        None if ECHEST_STATE.get() == 2 => {
            ECHEST.set(ECHEST_PENDING.take());
            ECHEST_STATE.set(0);
        }
        None => {}
    }
}

/// `EChestMemory.ITEMS`, if an ender chest has been seen.
pub fn echest_items() -> Option<Vec<Option<ItemStack>>> {
    ECHEST.with(|e| e.borrow().clone())
}

#[cfg(test)]
mod tests {
    #[test]
    fn bundle_grid_as_java() {
        assert_eq!([1, 4, 5, 11, 12, 13, 14, 16, 17].map(super::bundle_shown), [1, 4, 5, 11, 12, 8, 9, 11, 8]);
    }

    #[test]
    fn bundle_bar_as_java() {
        for (weight, bar) in [(1.0 / 64.0, (1, false, "1.56%")), (0.5, (47, false, "50.00%")), (1.0, (94, true, "100.00%"))] {
            let (filled, full, label) = super::bundle_bar(weight);
            assert_eq!((filled, full, &*label), bar);
        }
    }

    #[test]
    fn tropical_fish_as_java() {
        // the clownfish: kob, orange, white; the red lipped blenny: snooper, gray, red
        assert_eq!(super::tropical_variant("kob", 1, 0), 65536);
        assert_eq!(super::tropical_variant("snooper", 7, 14), 235340288);
        assert_eq!(super::tropical_variant("stripey", 0, 0), 257);
    }

    #[test]
    fn bare_slots_as_java() {
        // two rows of the bundle from (100, 50), the player's from 50 + 36 + 20
        let at = |x, y| super::bare_slot([x, y], [100, 50], 2);
        assert_eq!([at(99, 50), at(100, 49), at(262, 50)], [None; 3]);
        assert_eq!([at(100, 50), at(261, 50), at(118, 68), at(100, 86)], [Some(0), Some(8), Some(10), None]);
        assert_eq!([at(100, 106), at(261, 177), at(100, 178)], [Some(100), Some(135), None]);
    }

    #[test]
    fn tooltip_place_as_java() {
        assert_eq!(super::tooltip_place([10.9, 50.0], [320.0, 240.0], [100.0, 20.0]), [22.0, 38.0]);
        assert_eq!(super::tooltip_place([300.0, 235.0], [320.0, 240.0], [100.0, 40.0]), [188.0, 197.0]);
        assert_eq!(super::tooltip_place([60.0, 50.0], [120.0, 240.0], [100.0, 40.0])[0], 4.0);
    }
}
