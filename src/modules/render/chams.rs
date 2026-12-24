//! `systems.modules.render.Chams`. The entities' vertices are changed where the game builds them
//! (`native/chams.rs`); the picture through walls is drawn by `mixin/render/world_drawn.rs` (the
//! silhouettes) and `mixin/render/hand_drawn.rs` (the picture over them).
//!
//! `shader` None: Java raises the polygon offset around `submit`, which only queues the model in 26.3, so
//! nothing changes there either.
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, rgba};
use crate::settings::{ListOf, Setting, Settings, boolean, color, double, list};
use crate::utils;
use mod_api::ClientHost;
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

crate::meteor_enum!(
    enum Shader { Image => "Image", None => "None" }
);

#[derive(Clone)]
struct Options {
    entities: Setting<Vec<String>>,
    shader: Setting<Shader>,
    shader_color: Setting<Color>,
    ignore_self_depth: Setting<bool>,
    players: Setting<bool>,
    ignore_self: Setting<bool>,
    players_texture: Setting<bool>,
    players_color: Setting<Color>,
    players_scale: Setting<f64>,
    crystals: Setting<bool>,
    crystals_scale: Setting<f64>,
    crystals_bounce: Setting<f64>,
    crystals_rotation_speed: Setting<f64>,
    crystals_texture: Setting<bool>,
    crystals_color: Setting<Color>,
    hand: Setting<bool>,
    hand_texture: Setting<bool>,
    hand_color: Setting<Color>,
}

thread_local! {
    static OPTIONS: OnceCell<Options> = const { OnceCell::new() };
    /// `PlayerUtils.getPlayerColor`: the friends' own colour, by entity id.
    static FRIENDS: RefCell<HashMap<u32, Color>> = RefCell::default();
}

struct Chams;

pub fn register() {
    crate::modules::add(Info::new(Category::Render, "chams", "Tweaks rendering of entities."), |settings: &Settings| {
        OPTIONS.with(|o| o.set(make(settings)).ok());
        Chams
    });
}

fn make(settings: &Settings) -> Options {
    let walls = settings.group("Through Walls");
    let players = settings.group("Players");
    let crystals = settings.group("Crystals");
    let hand = settings.group("Hand");

    let entities = walls.add(
        list(ListOf::EntityType, "entities", "Select entities to show through walls.", &[]).filter(|_, id| utils::is_attackable(id)),
    );
    let shader = walls.add(Shader::setting("shader", "Renders a shader over of the entities.", Shader::Image));
    let s = shader.clone();
    let shader_color = walls.add(
        color("color", "The color that the shader is drawn with.", rgba(255, 255, 255, 150)).visible(move || s.get() != Shader::None),
    );
    let ignore_self_depth = walls.add(boolean("ignore-self", "Ignores yourself drawing the player.", true));

    let players_on = players.add(boolean("players", "Enables model tweaks for players.", false));
    let on = |s: &Setting<bool>| {
        let s = s.clone();
        move || s.get()
    };
    let ignore_self =
        players.add(boolean("ignore-self", "Ignores yourself when tweaking player models.", false).visible(on(&players_on)));
    let players_texture = players.add(boolean("texture", "Enables player model textures.", false).visible(on(&players_on)));
    let players_color =
        players.add(color("color", "The color of player models.", rgba(198, 135, 254, 150)).visible(on(&players_on)));
    let players_scale = players.add(double("scale", "Players scale.", 1.0).min(0.0).visible(on(&players_on)));

    let crystals_on = crystals.add(boolean("crystals", "Enables model tweaks for end crystals.", false));
    let crystals_scale = crystals.add(double("scale", "Crystal scale.", 0.6).min(0.0).visible(on(&crystals_on)));
    let crystals_bounce = crystals.add(double("bounce", "How high crystals bounce.", 0.6).min(0.0).visible(on(&crystals_on)));
    let crystals_rotation_speed = crystals.add(
        double("rotation-speed", "Multiplies the rotation speed of the crystal.", 0.3).min(0.0).visible(on(&crystals_on)),
    );
    let crystals_texture =
        crystals.add(boolean("texture", "Whether to render crystal model textures.", true).visible(on(&crystals_on)));
    let crystals_color = crystals
        .add(color("crystal-color", "The color of the of the crystal.", rgba(198, 135, 254, 255)).visible(on(&crystals_on)));

    let hand_on = hand.add(boolean("enabled", "Enables tweaks of hand rendering.", false));
    let hand_texture = hand.add(boolean("texture", "Whether to render hand textures.", false).visible(on(&hand_on)));
    let hand_color =
        hand.add(color("hand-color", "The color of your hand.", rgba(198, 135, 254, 150)).visible(on(&hand_on)));

    Options {
        entities,
        shader,
        shader_color,
        ignore_self_depth,
        players: players_on,
        ignore_self,
        players_texture,
        players_color,
        players_scale,
        crystals: crystals_on,
        crystals_scale,
        crystals_bounce,
        crystals_rotation_speed,
        crystals_texture,
        crystals_color,
        hand: hand_on,
        hand_texture,
        hand_color,
    }
}

impl Behaviour for Chams {
    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let host = &*host;
        FRIENDS.with_borrow_mut(|friends| {
            friends.clear();
            for e in utils::entities(host) {
                if utils::is_player(host, e) && utils::is_friend(host, e) {
                    friends.insert(e.id(), utils::player_color(host, e, rgba(0, 0, 0, 0)));
                }
            }
        });
    }
}

fn active<R>(f: impl FnOnce(&Options) -> R) -> Option<R> {
    if !crate::modules::is_active("chams") {
        return None;
    }
    OPTIONS.with(|o| o.get().map(f))
}

/// `Color.getPacked` as a vertex colour (red in the low byte).
fn vertex_color(c: Color) -> u32 {
    let b = |v: i32| v.clamp(0, 255) as u32;
    b(c.r) | b(c.g) << 8 | b(c.b) << 16 | b(c.a) << 24
}

/// How a model is painted: the colour of its vertices, and whether it keeps its texture.
#[derive(Clone, Copy)]
pub struct Paint {
    pub color: u32,
    pub texture: bool,
}

/// The paint of a player's body; `id` is none for this client's own player.
pub fn player_paint(id: Option<u32>) -> Option<Paint> {
    active(|o| {
        if !o.players.get() || (id.is_none() && o.ignore_self.get()) {
            return None;
        }
        let own = o.players_color.get();
        let friend = id.and_then(|id| FRIENDS.with_borrow(|f| f.get(&id).copied()));
        let color = friend.map_or(own, |c| crate::renderer::with_alpha(c, own.a));
        Some(Paint { color: vertex_color(color), texture: o.players_texture.get() })
    })?
}

/// How much larger players are drawn: others, and this client's own.
pub fn player_scale(own: bool) -> Option<f32> {
    active(|o| (o.players.get() && !(own && o.ignore_self.get())).then(|| o.players_scale.get() as f32))?
        .filter(|s| *s != 1.0)
}

pub fn hand_paint() -> Option<Paint> {
    active(|o| o.hand.get().then(|| Paint { color: vertex_color(o.hand_color.get()), texture: o.hand_texture.get() }))?
}

#[derive(Clone, Copy)]
pub struct Crystal {
    pub scale: f32,
    pub bounce: f32,
    pub rotation_speed: f32,
    pub paint: Paint,
}

pub fn crystal() -> Option<Crystal> {
    active(|o| {
        o.crystals.get().then(|| Crystal {
            scale: o.crystals_scale.get() as f32,
            bounce: o.crystals_bounce.get() as f32,
            rotation_speed: o.crystals_rotation_speed.get() as f32,
            paint: Paint { color: vertex_color(o.crystals_color.get()), texture: o.crystals_texture.get() },
        })
    })?
}

/// `EndCrystalRenderer.getY` with the bounce.
pub fn crystal_y(age: f32, bounce: f32) -> f32 {
    let g = (age * 0.2).sin() / 2.0 + 0.5;
    (g * g + g) * 0.4 * bounce - 1.4
}

/// What the renderer needs for the picture through walls. It may ask from another thread.
#[derive(Clone, Default)]
pub struct Through {
    /// The chosen entity types.
    pub kinds: Vec<String>,
    /// This client's own player is one of them.
    pub own: bool,
    pub color: [f32; 4],
    /// Where the fire's sprites are in the atlas: a burning player's flames are no part of its model.
    pub fire: Vec<[f32; 4]>,
}

static THROUGH: Mutex<Option<Through>> = Mutex::new(None);
static CPU_MODELS: AtomicBool = AtomicBool::new(false);

/// Before a frame's entities: notes what this frame draws.
pub fn begin_frame(fire: Vec<[f32; 4]>) {
    let through = active(|o| {
        let kinds = o.entities.get();
        (o.shader.get() == Shader::Image && !kinds.is_empty()).then(|| {
            let c = o.shader_color.get();
            Through {
                own: !o.ignore_self_depth.get() && kinds.iter().any(|k| k == "minecraft:player"),
                kinds,
                color: [c.r, c.g, c.b, c.a].map(|v| v.clamp(0, 255) as f32 / 255.0),
                fire,
            }
        })
    })
    .flatten();
    *THROUGH.lock().unwrap_or_else(PoisonError::into_inner) = through;
}

/// After each frame, for the next: whether its entities' vertices are read or changed, which the models
/// posed on the graphics card don't have.
pub fn frame() {
    let needed = active(|o| o.players.get() || (o.shader.get() == Shader::Image && !o.entities.with(Vec::is_empty)));
    CPU_MODELS.store(needed.unwrap_or(false) || super::esp::wants_vertices(), Ordering::Relaxed);
}

pub fn wants_cpu_models() -> bool {
    CPU_MODELS.load(Ordering::Relaxed)
}

pub fn through() -> Option<Through> {
    THROUGH.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Entities behind walls are drawn too: Horizon's own culling stays off, as vanilla has none.
pub fn shows_hidden() -> bool {
    let chams = active(|o| {
        (o.shader.get() == Shader::Image && !o.entities.with(Vec::is_empty)) || (o.players.get() && o.players_scale.get() > 1.0)
    });
    chams.unwrap_or(false) || super::esp::force_render()
}

/// The render side's own objects (`mixin/render/world_drawn.rs` and `hand_drawn.rs`): this crate has no
/// wgpu, so it only keeps them.
pub type Kept = Mutex<Option<Box<dyn std::any::Any + Send>>>;
/// What draws the silhouettes; the silhouettes of this frame, until the picture is drawn over them; and
/// what draws the picture and the blur.
pub static MASK_GPU: Kept = Mutex::new(None);
pub static MASK: Kept = Mutex::new(None);
pub static SCREEN_GPU: Kept = Mutex::new(None);

/// `chams.jpg` as RGBA and its size.
pub fn picture() -> Option<&'static (Vec<u8>, [u32; 2])> {
    static PICTURE: OnceLock<Option<(Vec<u8>, [u32; 2])>> = OnceLock::new();
    PICTURE
        .get_or_init(|| {
            use zune_jpeg::zune_core::{colorspace::ColorSpace, options::DecoderOptions};
            let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
            let data: &[u8] = include_bytes!("../../../assets/meteor_client/textures/chams.jpg");
            let mut decoder = zune_jpeg::JpegDecoder::new_with_options(data, options);
            let pixels = decoder.decode().ok()?;
            let (w, h) = decoder.dimensions()?;
            Some((pixels, [w as u32, h as u32]))
        })
        .as_ref()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_picture_decodes() {
        let (pixels, [w, h]) = super::picture().expect("a picture");
        assert_eq!((*w, *h), (1920, 1080));
        assert_eq!(pixels.len(), 1920 * 1080 * 4);
        assert!(pixels.iter().skip(3).step_by(4).all(|a| *a == 255));
        assert!(pixels.iter().any(|p| *p != pixels[0] && *p != 255));
    }
}
