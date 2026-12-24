//! `systems.hud.elements.MapHud`.
use super::renderer::{GRAY, HudRenderer};
use crate::gui::render::Renderer;
use crate::settings::{Setting, SettingColor, Settings, boolean, color, double, int};
use crate::systems::hud::{Behaviour, Info, Place, editor_open};
use mod_api::client::hud_layout::PoseOp;
use mod_api::{ClientHost, HostBlockStates, Identifier, ItemStack, Text};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

crate::meteor_enum!(
    pub enum Mode { SlotIndex => "SlotIndex", MapId => "MapId", Simple => "Simple" }
);
struct Set {
    mode: Setting<Mode>,
    slot_index: Setting<i32>,
    map_id: Setting<i32>,
    scale: Setting<f64>,
    background: Setting<bool>,
    background_color: Setting<SettingColor>,
}

fn set(settings: &Settings) -> Set {
    let g_general = settings.default_group();
    let g_visual = settings.group("Visual");
    let mode = g_general.add(Mode::setting("mode", "How to determine which map to render.", Mode::Simple));
    let slot_index = g_general.add(int("slot-index", "Which slot to grab the map from.", 0).visible({ let mode = mode.clone(); move || mode.get() == Mode::SlotIndex }).slider(0, 40));
    let map_id = g_general.add(int("map-id", "Which map id to render from. Must be in your inventory!", 0).visible({ let mode = mode.clone(); move || mode.get() == Mode::MapId }).no_slider());
    let scale = g_visual.add(double("scale", "How big to render the map.", 1.0).min(0.5).slider(0.5, 3));
    let background = g_visual.add(boolean("background", "Displays background.", false));
    let background_color = g_visual.add(color("background-color", "Color used for the background.", SettingColor::rgba(25, 25, 25, 50)).visible({ let background = background.clone(); move || background.get() }));
    Set { mode, slot_index, map_id, scale, background, background_color }
}

/// A decoration as `ClientboundMapItemDataPacket` gives it, which the mod API's map data leaves
/// out: `mixin/render/entity_data.rs`.
#[derive(Clone)]
pub struct Icon {
    /// Its place in the registry `minecraft:map_decoration_type`.
    pub kind: i32,
    pub x: i8,
    pub y: i8,
    pub rot: i8,
    pub name: Option<String>,
}

/// The sprites of the decoration types; an empty one is not drawn (`renderOnFrame` is false).
const SPRITES: [&str; 40] = [
    "", "frame", "", "", "target_x", "target_point", "", "", "woodland_mansion", "ocean_monument", "white_banner",
    "orange_banner", "magenta_banner", "light_blue_banner", "yellow_banner", "lime_banner", "pink_banner",
    "gray_banner", "light_gray_banner", "cyan_banner", "purple_banner", "blue_banner", "brown_banner",
    "green_banner", "red_banner", "black_banner", "red_x", "desert_village", "plains_village", "savanna_village",
    "snowy_village", "taiga_village", "jungle_temple", "swamp_hut", "trial_chambers", "abandoned_camp",
    "ancient_city", "desert_pyramid", "mineshaft", "warm_ocean_ruins",
];

thread_local! {
    static ICONS: RefCell<HashMap<i32, Vec<Icon>>> = RefCell::default();
    /// The pictures in the game's memory: the map's colours when each was made.
    static PICTURES: RefCell<HashMap<i32, Vec<u8>>> = RefCell::default();
}

pub fn note(id: i32, icons: Vec<Icon>) {
    ICONS.with_borrow_mut(|m| m.insert(id, icons));
}

pub fn forget() {
    ICONS.with_borrow_mut(HashMap::clear);
}

impl Icon {
    /// `GuiGraphicsExtractor.map`'s loop over the decorations, on a map at `(x, y)`.
    fn draw(&self, r: &mut Renderer, x: f64, y: f64, scale: f64) {
        let sprite = usize::try_from(self.kind).ok().and_then(|k| SPRITES.get(k)).filter(|s| !s.is_empty());
        let Some(sprite) = sprite else { return };
        let at = [f32::from(self.x) / 2.0 + 64.0, f32::from(self.y) / 2.0 + 64.0];
        let k = scale as f32;
        r.push(vec![PoseOp::Translate(x as f32, y as f32), PoseOp::Scale(k, k)]);
        r.push(vec![
            PoseOp::Translate(at[0], at[1]),
            PoseOp::Rotate((f32::from(self.rot) * 360.0 / 16.0).to_radians()),
            // the quad's top is at 1 and its bottom at -1
            PoseOp::Scale(4.0, -4.0),
            PoseOp::Translate(-0.125, -0.125),
            // whole numbers for the quad's corners
            PoseOp::Scale(0.125, 0.125),
        ]);
        let id = format!("minecraft:textures/map/decorations/{sprite}.png");
        r.image(&id, -8.0, -8.0, 16.0, 16.0, [8, 8], [8, 8], u32::MAX);
        r.pop();
        if let Some(name) = &self.name {
            let width = crate::gui::vanilla_width(name) as f32;
            let by = (25.0 / width).clamp(0.0, 6.0 / 9.0);
            r.push(vec![PoseOp::Translate(at[0] - width * by / 2.0, at[1] + 4.0), PoseOp::Scale(by, by)]);
            r.quad(-1.0, -1.0, width as f64 + 2.0, 10.0, crate::renderer::rgba(0, 0, 0, 128));
            r.line(Text::literal(name.as_str()), u32::MAX, false);
            r.pop();
        }
        r.pop();
    }
}

/// `renderer.graphics.map`.
pub fn draw(r: &mut Renderer, id: i32, x: f64, y: f64, scale: f64) {
    r.sprite(&picture_id(id), [128.0; 2], [x, y, 128.0 * scale, 128.0 * scale]);
    let icons = ICONS.with_borrow(|m| m.get(&id).cloned()).unwrap_or_default();
    icons.iter().for_each(|i| i.draw(r, x, y, scale));
}

fn picture_id(id: i32) -> String {
    format!("meteor_client:hud/map_{id}")
}

/// `MapRenderer.update`: the picture of map `id` when its colours changed.
pub fn update_picture(host: &dyn ClientHost, id: i32) -> bool {
    let Some(map) = host.map_data(id) else { return false };
    let known = PICTURES.with_borrow(|p| p.get(&id).map(|c| *c == map.colors));
    if known == Some(true) {
        return true;
    }
    PICTURES.with_borrow_mut(|p| p.insert(id, map.colors.clone()));
    crate::gui::later_quietly(move |host| {
        let states = host.block_states();
        let colors: Vec<[u8; 4]> = (0..=255).map(|c| states.map_color_rgba(c).unwrap_or_default()).collect();
        let rgba: Vec<u8> = map.colors.iter().flat_map(|c| colors[*c as usize]).collect();
        let Ok(name) = Identifier::parse(&picture_id(id)) else { return };
        let done = if known.is_none() {
            host.create_dynamic_texture(&name, 128, 128, &rgba).is_ok()
        } else {
            host.update_dynamic_texture_region(&name, [0, 0], [128, 128], &rgba).is_ok()
        };
        if !done {
            eprintln!("[meteor-client] map {id} has no picture");
        }
    });
    true
}

struct Map {
    set: Set,
    place: Rc<Place>,
    map: Option<i32>,
}

/// `DataComponents.MAP_ID`.
pub fn map_id(stack: Option<&ItemStack>) -> Option<i32> {
    let patch = stack?.components()?.as_nbt();
    patch.iter().find(|(k, _)| k.to_string_lossy() == "minecraft:map_id").and_then(|(_, v)| match v {
        mod_api::Tag::Int(id) => Some(*id),
        _ => None,
    })
}

impl Behaviour for Map {
    fn tick(&mut self, r: &HudRenderer) {
        let scale = self.set.scale.get();
        self.place.set_size(128.0 * scale, 128.0 * scale);
        if r.host.local_player().is_none() {
            return;
        }
        let find = |good: &dyn Fn(i32) -> bool| {
            let found = crate::inv::find(r.host, &|s| map_id(s).is_some_and(good));
            found.found().then_some(found.slot)
        };
        let slot = match self.set.mode.get() {
            Mode::SlotIndex => Some(self.set.slot_index.get()),
            Mode::MapId => find(&|id| id == self.set.map_id.get()),
            Mode::Simple => find(&|_| true),
        };
        let stack = slot.and_then(|s| crate::inv::stack(r.host, s));
        self.map = map_id(stack.as_ref()).filter(|id| update_picture(r.host, *id));
    }
    fn render(&mut self, r: &mut HudRenderer) {
        let [x, y, w, h] = self.place.rect();
        let Some(id) = self.map else {
            if editor_open() {
                r.quad(x, y, w, h, self.set.background_color.get());
                r.line(x, y, x + w, y + h, GRAY);
                r.line(x + w, y, x, y + h, GRAY);
            }
            return;
        };
        if self.set.background.get() {
            r.quad(x, y, w, h, self.set.background_color.get());
        }
        let scale = self.set.scale.get();
        r.post(move |r| r.map(id, x, y, scale));
    }
}

fn create(settings: &Settings, place: &Rc<Place>) -> Box<dyn Behaviour> {
    Box::new(Map { set: set(settings), place: place.clone(), map: None })
}

pub fn info() -> Info {
    Info::new("map", "Displays the contents of a map on your Hud.", create)
}
