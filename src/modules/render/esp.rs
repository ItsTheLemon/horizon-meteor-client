//! `systems.modules.render.ESP`. Glow, Shader and Wireframe work on the vertices the game gives its own
//! glowing outline (`Game::mark_outline`): Glow leaves them there in ESP's colour; for the other two the
//! event answers with a key instead of a colour, and `native/esp.rs` takes the vertices that come with it.
//! Shader's silhouettes and outline are drawn by `native/outline.rs`.
use crate::gui::render::Renderer;
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, ShapeMode, col, rgba, with_alpha};
use crate::settings::{ListOf, Setting, Settings, boolean, color, double, int, list};
use crate::utils;
use mod_api::{ClientHost, CrosshairTarget, DrawContext, EntityRef, MobCategory, SubmitCustomGeometryEvent};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, PoisonError};

crate::meteor_enum!(
    enum Mode { Box => "Box", Wireframe => "Wireframe", Flat => "2D", Shader => "Shader", Glow => "Glow" }
);
crate::meteor_enum!(
    enum ColorMode { EntityType => "Entity Type", Distance => "Distance", Health => "Health" }
);

/// A vertex of a silhouette: position (3), texture place (2), layer and colour (red in the low byte).
pub type Point = [u32; 7];
/// The `layer` of a point that is drawn blended and without a texture (`WORLD_COLORED`).
pub const PLAIN: u32 = u32::MAX;

/// `EntityOutlineShader`'s and `StorageOutlineShader`'s framebuffer and uniforms.
#[derive(Clone, Default)]
pub struct Outline {
    pub points: Vec<Point>,
    pub width: i32,
    pub fill_opacity: f32,
    pub shape_mode: i32,
    pub glow_multiplier: f32,
}

/// The frame's outlines: the entities' and the storage blocks'. The renderer may ask from another thread.
pub static ENTITIES: Mutex<Option<Outline>> = Mutex::new(None);
pub static STORAGE: Mutex<Option<Outline>> = Mutex::new(None);

/// `native/outline.rs`'s functions, for the mixins that are compiled in the renderer's crate.
pub static WORLD_DRAWN: super::chams::Kept = Mutex::new(None);
pub static HAND_DRAWN: super::chams::Kept = Mutex::new(None);

pub fn outline(of: &Mutex<Option<Outline>>) -> Option<Outline> {
    of.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// What the event said about an entity instead of a colour.
#[derive(Clone, Copy)]
pub struct Key {
    pub id: u32,
    /// ESP's colour, 0xRRGGBB.
    pub rgb: u32,
    /// The game's own outline of the entity.
    pub vanilla: Option<u32>,
    /// ESP itself wants the vertices.
    esp: bool,
}
const KEY: u32 = 0x5E_0000;

struct Shared {
    mode: Setting<Mode>,
    outline_width: Setting<i32>,
    glow_multiplier: Setting<f64>,
    shape_mode: Setting<ShapeMode>,
    fill_opacity: Setting<f64>,
}

thread_local! {
    static SHARED: OnceCell<Shared> = const { OnceCell::new() };
    static KEYS: RefCell<Vec<Key>> = RefCell::default();
    /// The entities the event was asked for in this frame.
    static ASKED: RefCell<HashSet<u32>> = RefCell::default();
    /// Those of them that ESP shows (`!shouldSkip`).
    static SHOWN: RefCell<HashSet<u32>> = RefCell::default();
    /// The mob being drawn is invisible and is to be seen (`mixin/render/seen_open.rs`).
    pub static SEEN: Cell<bool> = const { Cell::new(false) };
    /// The same for the mob whose name is asked for (`mixin/render/named_mob.rs`).
    pub static NAMED: Cell<bool> = const { Cell::new(false) };
    /// The entities whose faces other modules draw ([`set_wired`]).
    static WIRED: RefCell<HashMap<&'static str, HashSet<u32>>> = RefCell::default();
    /// Wireframe: the entities' faces in the world.
    static FACES: RefCell<HashMap<u32, Vec<[[f64; 3]; 4]>>> = RefCell::default();
}

fn mode() -> Option<Mode> {
    if !crate::modules::is_active("esp") {
        return None;
    }
    SHARED.with(|s| s.get().map(|s| s.mode.get()))
}

/// `WireframeEntityRenderer.render` for another module: from the next frame on [`wire_faces`] has these entities.
/// The module passes its `entity_outline` on to [`wire`].
pub fn set_wired(module: &'static str, ids: HashSet<u32>) {
    WIRED.with_borrow_mut(|w| {
        if ids.is_empty() {
            w.remove(module);
        } else {
            w.insert(module, ids);
        }
    });
}

fn wired(id: u32) -> bool {
    WIRED.with_borrow(|w| w.values().any(|ids| ids.contains(&id)))
}

pub fn wire(id: u32, outline: &mut Option<u32>) {
    if wired(id) && super::chams::wants_cpu_models() && outline.and_then(key).is_none() {
        mark_key(Key { id, rgb: 0, vanilla: *outline, esp: false }, outline);
    }
}

/// The entity's faces in the world this frame.
pub fn wire_faces(id: u32) -> Vec<[[f64; 3]; 4]> {
    FACES.with_borrow(|f| f.get(&id).cloned().unwrap_or_default())
}

fn mark_key(key: Key, outline: &mut Option<u32>) {
    KEYS.with_borrow_mut(|k| {
        if k.len() <= 0xFFFF {
            k.push(key);
            *outline = Some(KEY | (k.len() as u32 - 1));
        }
    });
}

/// The entities' vertices are wanted: they must be posed on the processor.
pub fn wants_vertices() -> bool {
    matches!(mode(), Some(Mode::Shader | Mode::Wireframe)) || WIRED.with_borrow(|w| !w.is_empty())
}

/// `forceRender`: no culling (Wireframe takes every entity of the level itself).
pub fn force_render() -> bool {
    matches!(mode(), Some(Mode::Shader | Mode::Glow | Mode::Wireframe)) || WIRED.with_borrow(|w| !w.is_empty())
}

/// `isInvisibleTo`: an entity that ESP shows is seen.
pub fn shows_invisible(id: u32) -> bool {
    SHOWN.with_borrow(|s| s.contains(&id)) && crate::modules::is_active("esp")
}

/// Before a frame's entities.
pub fn begin_frame() {
    KEYS.with_borrow_mut(Vec::clear);
    ASKED.with_borrow_mut(HashSet::clear);
    FACES.with_borrow_mut(HashMap::clear);
    SHOWN.with_borrow_mut(HashSet::clear);
    let outline = (mode() == Some(Mode::Shader)).then(|| {
        SHARED.with(|s| {
            s.get().map(|s| Outline {
                points: Vec::new(),
                width: s.outline_width.get(),
                fill_opacity: s.fill_opacity.get() as f32,
                shape_mode: s.shape_mode.get() as i32,
                glow_multiplier: s.glow_multiplier.get() as f32,
            })
        })
    });
    *ENTITIES.lock().unwrap_or_else(PoisonError::into_inner) = outline.flatten();
}

pub fn asked(id: u32) -> bool {
    ASKED.with_borrow(|a| a.contains(&id))
}

pub fn key(rgb: u32) -> Option<Key> {
    if rgb & 0xFF_0000 != KEY {
        return None;
    }
    KEYS.with_borrow(|k| k.get((rgb & 0xFFFF) as usize).copied())
}

/// An entity's vertices, camera-relative, four to a face; `model` says whether a face is from a model and
/// not an item or a block.
pub fn collect(key: Key, camera: [f64; 3], points: impl Iterator<Item = Point>, model: impl Fn(&[Point]) -> bool) {
    let points: Vec<Point> = points.collect();
    let mode = mode();
    if key.esp && mode != Some(Mode::Wireframe) {
        if let Some(o) = ENTITIES.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
            o.points.extend(&points);
        }
    }
    if !(key.esp && mode == Some(Mode::Wireframe)) && !wired(key.id) {
        return;
    }
    // `WireframeEntityRenderer`: `submitModel` and custom geometry, no items and no block models
    FACES.with_borrow_mut(|f| {
        let at = |p: &Point| std::array::from_fn(|i| camera[i] + f64::from(f32::from_bits(p[i])));
        let faces = points.chunks_exact(4).filter(|q| model(q)).map(|q| std::array::from_fn(|i| at(&q[i])));
        f.entry(key.id).or_default().extend(faces);
    });
}

struct Esp {
    /// `lineColor` and `sideColor`: an entity whose colour has faded out is drawn in the last one's.
    line: Color,
    side: Color,
    mode: Setting<Mode>,
    highlight_target: Setting<bool>,
    target_hitbox: Setting<bool>,
    ignore_self: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    fill_opacity: Setting<f64>,
    fade_distance: Setting<f64>,
    entities: Setting<Vec<String>>,
    color_mode: Setting<ColorMode>,
    friend_override: Setting<bool>,
    non_living_color: Setting<Color>,
    players_color: Setting<Color>,
    animals_color: Setting<Color>,
    water_animals_color: Setting<Color>,
    monsters_color: Setting<Color>,
    ambient_color: Setting<Color>,
    misc_color: Setting<Color>,
    target_color: Setting<Color>,
    target_hitbox_color: Setting<Color>,
    count: usize,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Render, "esp", "Renders entities through walls."), Esp::new);
}

impl Esp {
    fn new(settings: &Settings) -> Self {
        let general = settings.default_group();
        let colors = settings.group("Colors");

        let mode = general.add(Mode::setting("mode", "Rendering mode.", Mode::Shader));
        let highlight_target = general.add(boolean("highlight-target", "highlights the currently targeted entity differently", false));
        let h = highlight_target.clone();
        let target_hitbox =
            general.add(boolean("target-hitbox", "draw the hitbox of the target entity", true).visible(move || h.get()));
        let m = mode.clone();
        let outline_width = general.add(
            int("outline-width", "The width of the shader outline.", 2)
                .visible(move || m.get() == Mode::Shader)
                .range(1, 10)
                .slider(1, 5),
        );
        let m = mode.clone();
        let glow_multiplier = general.add(
            double("glow-multiplier", "Multiplier for glow effect", 3.5)
                .visible(move || m.get() == Mode::Shader)
                .decimal_places(3)
                .min(0)
                .slider_max(10),
        );
        let ignore_self = general.add(boolean("ignore-self", "Ignores yourself drawing the shader.", true));
        let m = mode.clone();
        let shape_mode = general.add(
            ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both).visible(move || m.get() != Mode::Glow),
        );
        let (s, m) = (shape_mode.clone(), mode.clone());
        let fill_opacity = general.add(
            double("fill-opacity", "The opacity of the shape fill.", 0.3)
                .visible(move || s.get() != ShapeMode::Lines && m.get() != Mode::Glow)
                .range(0, 1)
                .slider_max(1),
        );
        let fade_distance = general.add(
            double("fade-distance", "The distance from an entity where the color begins to fade.", 3.0).min(0).slider_max(12),
        );
        let entities = general.add(list(ListOf::EntityType, "entities", "Select specific entities.", &["minecraft:player"]));

        let color_mode = colors.add(ColorMode::setting("color-mode", "Determines the colors used for entities.", ColorMode::EntityType));
        let c = color_mode.clone();
        let friend_override = colors.add(
            boolean("show-friend-colors", "Whether or not to override the distance/health color of friends with the friend color.", true)
                .visible(move || matches!(c.get(), ColorMode::Distance | ColorMode::Health)),
        );
        let c = color_mode.clone();
        let non_living_color = colors.add(
            color("non-living-entity-color", "The color used for non living entities such as dropped items.", rgba(25, 25, 25, 255))
                .visible(move || c.get() == ColorMode::Health),
        );
        let by_type = |name, description, value| {
            let c = color_mode.clone();
            colors.add(color(name, description, value).visible(move || c.get() == ColorMode::EntityType))
        };
        let players_color = by_type("players-color", "The other player's color.", rgba(255, 255, 255, 255));
        let animals_color = by_type("animals-color", "The animal's color.", rgba(25, 255, 25, 255));
        let water_animals_color = by_type("water-animals-color", "The water animal's color.", rgba(25, 25, 255, 255));
        let monsters_color = by_type("monsters-color", "The monster's color.", rgba(255, 25, 25, 255));
        let ambient_color = by_type("ambient-color", "The ambient's color.", rgba(25, 25, 25, 255));
        let misc_color = by_type("misc-color", "The misc color.", rgba(175, 175, 175, 255));
        let h = highlight_target.clone();
        let target_color = colors.add(color("target-color", "The target color.", rgba(200, 200, 200, 255)).visible(move || h.get()));
        let (h, t) = (highlight_target.clone(), target_hitbox.clone());
        let target_hitbox_color = colors.add(
            color("target-hitbox-color", "The target hitbox color.", rgba(100, 200, 200, 255)).visible(move || h.get() && t.get()),
        );

        let shared = Shared {
            mode: mode.clone(),
            outline_width,
            glow_multiplier,
            shape_mode: shape_mode.clone(),
            fill_opacity: fill_opacity.clone(),
        };
        SHARED.with(|s| s.set(shared).ok());
        Esp {
            line: rgba(255, 255, 255, 255),
            side: rgba(255, 255, 255, 255),
            mode,
            highlight_target,
            target_hitbox,
            ignore_self,
            shape_mode,
            fill_opacity,
            fade_distance,
            entities,
            color_mode,
            friend_override,
            non_living_color,
            players_color,
            animals_color,
            water_animals_color,
            monsters_color,
            ambient_color,
            misc_color,
            target_color,
            target_hitbox_color,
            count: 0,
        }
    }

    fn target(host: &dyn ClientHost) -> Option<EntityRef> {
        match host.crosshair_target() {
            Some(CrosshairTarget::Entity { entity, .. }) => Some(entity),
            _ => None,
        }
    }

    fn is_target(&self, host: &dyn ClientHost, e: EntityRef) -> bool {
        self.highlight_target.get() && Self::target(host) == Some(e)
    }

    fn skip(&self, host: &dyn ClientHost, camera: [f64; 3], e: EntityRef, kind: &str) -> bool {
        if self.is_target(host, e) {
            return false;
        }
        if !self.entities.with(|l| l.iter().any(|k| k == kind)) {
            return true;
        }
        if self.ignore_self.get() && host.local_player().map(|p| p.entity()) == Some(e) {
            return true;
        }
        if host.camera_entity() == Some(e) && host.camera_type() == mod_api::CameraType::FirstPerson {
            return true;
        }
        e.position(host).is_none_or(|p| !utils::in_render_distance(host, camera, p))
    }

    /// `getColor`: `None` when the entity is not listed or has faded out.
    fn color(&self, host: &dyn ClientHost, camera: [f64; 3], e: EntityRef, kind: &str) -> Option<Color> {
        if self.is_target(host, e) {
            return Some(self.target_color.get());
        }
        if !self.entities.with(|l| l.iter().any(|k| k == kind)) {
            return None;
        }
        let fade = self.fade_distance.get();
        let distance = utils::distance_to_camera(host, camera, e);
        let mut alpha = if distance <= fade { distance / fade } else { 1.0 };
        if alpha <= 0.075 {
            alpha = 0.0;
        }
        if alpha == 0.0 {
            return None;
        }
        let c = self.type_color(host, camera, e, kind);
        Some(with_alpha(c, (c.a as f64 * alpha) as i32))
    }

    fn colors(&mut self, host: &dyn ClientHost, camera: [f64; 3], e: EntityRef, kind: &str) {
        if let Some(c) = self.color(host, camera, e, kind) {
            self.line = c;
            self.side = with_alpha(c, (f64::from(c.a) * self.fill_opacity.get()) as i32);
        }
    }

    fn type_color(&self, host: &dyn ClientHost, camera: [f64; 3], e: EntityRef, kind: &str) -> Color {
        let player = kind == "minecraft:player";
        match self.color_mode.get() {
            ColorMode::EntityType => {
                if player {
                    return utils::player_color(host, e, self.players_color.get());
                }
                match utils::category(host, e) {
                    Some(MobCategory::Creature) => self.animals_color.get(),
                    Some(
                        MobCategory::WaterAmbient
                        | MobCategory::WaterCreature
                        | MobCategory::UndergroundWaterCreature
                        | MobCategory::Axolotls,
                    ) => self.water_animals_color.get(),
                    Some(MobCategory::Monster) => self.monsters_color.get(),
                    Some(MobCategory::Ambient) => self.ambient_color.get(),
                    _ => self.misc_color.get(),
                }
            }
            _ if self.friend_override.get() && player && utils::is_friend(host, e) => {
                crate::systems::config::get().friend_color.get()
            }
            ColorMode::Health => utils::color_from_health(host, e, self.non_living_color.get()),
            ColorMode::Distance => utils::color_from_distance(utils::distance_to_camera(host, camera, e)),
        }
    }
}

impl Behaviour for Esp {
    fn entity_outline(&mut self, _: &Module, host: &dyn ClientHost, id: u32, kind: &str, outline: &mut Option<u32>) {
        ASKED.with_borrow_mut(|a| a.insert(id));
        let (Some(e), Some(camera)) = (host.entity(id), host.camera()) else { return };
        // `native/esp.rs` asks for the entities the game draws without an outline, and gives no type
        let own = kind.is_empty().then(|| utils::kind(host, e));
        let kind = own.as_deref().unwrap_or(kind);
        if self.skip(host, camera.position, e, kind) {
            return;
        }
        SHOWN.with_borrow_mut(|s| s.insert(id));
        let mode = self.mode.get();
        // drawn as custom geometry, which has no outline; `OutlineRenderCommandQueue` leaves out moving blocks
        let none = match mode {
            Mode::Glow => matches!(kind, "minecraft:painting" | "minecraft:experience_orb"),
            Mode::Shader => matches!(kind, "minecraft:painting" | "minecraft:experience_orb" | "minecraft:falling_block"),
            Mode::Wireframe => false,
            Mode::Box | Mode::Flat => true,
        };
        if none {
            return;
        }
        // Wireframe has its colour in `render_3d`
        let rgb = match self.color(host, camera.position, e, kind) {
            Some(c) => crate::renderer::argb(c) & 0x00FF_FFFF,
            None if mode == Mode::Wireframe => 0,
            None => return,
        };
        if mode == Mode::Glow {
            *outline = Some(rgb);
        } else if super::chams::wants_cpu_models() {
            let vanilla = match outline.and_then(key) {
                Some(other) => other.vanilla,
                None => *outline,
            };
            mark_key(Key { id, rgb, vanilla, esp: true }, outline);
        }
    }

    fn render_3d(&mut self, _: &Module, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        let mode = self.mode.get();
        if mode == Mode::Flat {
            return;
        }
        let camera = event.view.camera;
        let partial = event.view.partial_tick;
        let target = if self.highlight_target.get() && self.target_hitbox.get() { Self::target(host) } else { None };
        let mut r = Renderer3D::default();
        self.count = 0;
        for e in utils::entities(host) {
            let kind = utils::kind(host, e);
            if target != Some(e) && self.skip(host, camera, e, &kind) {
                continue;
            }
            self.count += 1;
            if target != Some(e) && mode != Mode::Box && mode != Mode::Wireframe {
                continue;
            }
            self.colors(host, camera, e, &kind);
            if mode == Mode::Wireframe {
                let shape = self.shape_mode.get();
                FACES.with_borrow(|faces| {
                    for face in faces.get(&e.id()).into_iter().flatten() {
                        r.side(*face, self.side, self.line, shape);
                    }
                });
            }
            let is_target = self.is_target(host, e);
            if !(mode == Mode::Box || (self.target_hitbox.get() && is_target)) {
                continue;
            }
            let mut shape = self.shape_mode.get();
            if is_target && mode != Mode::Box {
                shape = ShapeMode::Lines;
            }
            if is_target {
                self.line = self.target_hitbox_color.get();
            }
            let (Some(now), Some(lerped), Some([min, max])) =
                (e.position(host), utils::lerped_position(host, e, partial), e.bounding_box(host))
            else {
                continue;
            };
            let shift = |p: [f64; 3]| [0, 1, 2].map(|i| p[i] + lerped[i] - now[i]);
            r.boxed(shift(min), shift(max), self.side, self.line, shape, 0);
        }
        r.flush(event.draw);
    }

    fn render_2d(&mut self, _: &Module, host: &dyn ClientHost, draw: &mut dyn DrawContext) {
        if self.mode.get() != Mode::Flat {
            return;
        }
        let Some(camera) = host.camera() else { return };
        let window = utils::window(host);
        let mut r = Renderer::new();
        self.count = 0;
        for e in utils::entities(host) {
            let kind = utils::kind(host, e);
            if self.skip(host, camera.position, e, &kind) {
                continue;
            }
            let (Some(now), Some(lerped), Some([min, max])) =
                (e.position(host), utils::lerped_position(host, e, camera.partial_tick), e.bounding_box(host))
            else {
                continue;
            };
            let (mut lo, mut hi) = ([f64::MAX; 2], [0.0f64; 2]);
            let mut behind = false;
            for corner in 0..8 {
                let at = [0, 1, 2].map(|i| (if corner >> i & 1 == 1 { max[i] } else { min[i] }) + lerped[i] - now[i]);
                let [x, y, w] = utils::to_screen(&camera, window, at);
                if w <= 0.0 {
                    behind = true;
                    break;
                }
                lo = [lo[0].min(x), lo[1].min(y)];
                hi = [hi[0].max(x), hi[1].max(y)];
            }
            if behind {
                continue;
            }
            self.colors(host, camera.position, e, &kind);
            let (side, line) = (self.side, self.line);
            let shape = self.shape_mode.get();
            let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
            if shape != ShapeMode::Lines && side.a > 0 {
                r.quad(lo[0], lo[1], w, h, col(side));
            }
            if shape != ShapeMode::Sides {
                r.quad(lo[0], lo[1], 1.0, h, col(line));
                r.quad(hi[0], lo[1], 1.0, h, col(line));
                r.quad(lo[0], lo[1], w, 1.0, col(line));
                r.quad(lo[0], hi[1], w, 1.0, col(line));
            }
            self.count += 1;
        }
        r.finish(draw, host, crate::gui::gui_scale(host));
    }

    fn info_string(&self) -> Option<String> {
        Some(self.count.to_string())
    }
}
