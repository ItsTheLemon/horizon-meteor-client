//! `modules/render/ItemPhysics.java`. The module's renderer for dropped items stands in for the
//! game's while it is on (`mixin/render/item_renderer.rs`); what Java reads off the item's model
//! is taken where the game hands an item over (`mixin/render/item_physics_info.rs`).
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean};
use mod_api::{BlockEntityDrawContext, EntityRenderState, EntityRenderer, ItemDisplayContext};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

const PIXEL_SIZE: f32 = 1.0 / 16.0;

static ACTIVE: AtomicBool = AtomicBool::new(false);
static RANDOM_ROTATION: AtomicBool = AtomicBool::new(true);
static ITEMS: LazyLock<Mutex<HashMap<u32, Vec<Layer>>>> = LazyLock::new(Default::default);
/// The dropped items touching water, as of the last tick.
static IN_WATER: LazyLock<Mutex<Vec<u32>>> = LazyLock::new(Default::default);

/// One model layer: its ground `ItemTransform` as translation, rotation (axis, degrees) and
/// scale, whether it is flat, and `ModelInfo`'s offsets.
#[derive(Clone)]
pub struct Layer {
    pub translation: [f32; 3],
    pub axis: [f32; 3],
    pub degrees: f32,
    pub scale: [f32; 3],
    pub flat: bool,
    pub offset_y: f32,
    pub offset_z: f32,
}

/// `ItemPhysics.getInfo`, on the corners of a layer's quads: flat, `offsetY`, `offsetZ`.
pub fn model_info(corners: impl Iterator<Item = [f32; 3]>) -> (bool, f32, f32) {
    // `Float.MIN_VALUE`, the smallest positive float, as Java starts the maxima.
    let mut min = [f32::MAX; 3];
    let mut max = [f32::from_bits(1); 3];
    for c in corners {
        for i in 0..3 {
            min[i] = min[i].min(c[i]);
            max[i] = max[i].max(c[i]);
        }
    }
    for i in 0..3 {
        if min[i] == f32::MAX {
            min[i] = 0.0;
        }
        if max[i] == f32::from_bits(1) {
            max[i] = 1.0;
        }
    }
    let [x, y, z]: [f32; 3] = std::array::from_fn(|i| max[i] - min[i]);
    (x > PIXEL_SIZE && y > PIXEL_SIZE && z <= PIXEL_SIZE, 0.5 - min[1], -max[2])
}

pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

pub fn note(id: u32, layers: Vec<Layer>) {
    if let Ok(mut items) = ITEMS.lock() {
        items.insert(id, layers);
    }
}

/// `RandomSource` (the legacy generator).
struct Random(u64);

impl Random {
    fn seeded(seed: i64) -> Self {
        Self((seed as u64 ^ 0x5_DEEC_E66D) & ((1 << 48) - 1))
    }
    fn next_float(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(0x5_DEEC_E66D).wrapping_add(0xB) & ((1 << 48) - 1);
        (self.0 >> 24) as f32 * 5.960_464_5e-8
    }
}

/// `ItemClusterRenderState.getRenderedAmount`.
fn rendered_amount(count: u32) -> u32 {
    match count {
        0..=1 => 1,
        2..=16 => 2,
        17..=32 => 3,
        33..=48 => 4,
        _ => 5,
    }
}

pub struct Renderer;

impl EntityRenderer for Renderer {
    fn submit(&self, entity: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let Some(stack) = entity.item.as_ref().and_then(|i| i.stack.as_ref()) else { return Ok(()) };
        let Some(layers) = ITEMS.lock().ok().and_then(|items| items.get(&entity.id).cloned()) else { return Ok(()) };
        let in_water = IN_WATER.lock().is_ok_and(|w| w.contains(&entity.id));
        let mut random = Random::seeded(i64::from(entity.id).wrapping_mul(89_748_956));
        let count = rendered_amount(stack.count());
        let seed = entity.id as i32;
        for layer in &layers {
            // The game's draw applies the ground transform itself: everything below is done in
            // the frame that transform leaves, and it is undone again before the draw.
            let t = layer.translation;
            draw.push();
            // `applyTransformation`: the transform with its height translation zeroed.
            draw.translate([0.0, -t[1], 0.0]);
            draw.translate(t);
            draw.rotate_about(layer.axis, layer.degrees, [0.0; 3]);
            draw.scale(layer.scale);
            draw.translate([-0.5; 3]);
            draw.translate([0.0, layer.offset_y, 0.0]);
            if in_water {
                draw.translate([0.0, 0.333, 0.0]);
            }
            if layer.flat {
                draw.rotate_about([1.0, 0.0, 0.0], 90.0, [0.0; 3]);
                draw.translate([0.0, 0.0, layer.offset_z]);
            }
            if RANDOM_ROTATION.load(Ordering::Relaxed) {
                let (axis, pivot) = if layer.flat {
                    ([0.0, 0.0, 1.0], [0.5, 0.5, 0.0])
                } else {
                    ([0.0, 1.0, 0.0], [0.5, 0.0, 0.5])
                };
                let degrees = (random.next_float() * 2.0 - 1.0) * 90.0;
                draw.rotate_about(axis, degrees, pivot);
            }
            // `translate`: y and z trade places for a flat model.
            let shift = |x: f32, y: f32, z: f32| if layer.flat { [x, z, -y] } else { [x, y, z] };
            for copy in 0..count {
                draw.push();
                if copy > 0 {
                    let x = (random.next_float() * 2.0 - 1.0) * 0.25;
                    let z = (random.next_float() * 2.0 - 1.0) * 0.25;
                    draw.translate(shift(x, 0.0, z));
                }
                draw.translate([0.5; 3]);
                draw.scale(layer.scale.map(|s| 1.0 / s));
                draw.rotate_about(layer.axis, -layer.degrees, [0.0; 3]);
                draw.translate(t.map(|v| -v));
                draw.item(stack, ItemDisplayContext::Ground, None, seed);
                draw.pop();
                let y = (random.next_float() * PIXEL_SIZE).max(PIXEL_SIZE / 2.0);
                draw.translate(shift(0.0, y, 0.0));
            }
            draw.pop();
        }
        Ok(())
    }
}

struct ItemPhysics {
    random_rotation: Setting<bool>,
}

impl Behaviour for ItemPhysics {
    fn on_activate(&mut self, _: &Module, _: &mut dyn mod_api::ClientHost) {
        RANDOM_ROTATION.store(self.random_rotation.get(), Ordering::Relaxed);
        ACTIVE.store(true, Ordering::Relaxed);
    }
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn mod_api::ClientHost) {
        ACTIVE.store(false, Ordering::Relaxed);
    }
    fn tick_pre(&mut self, _: &Module, _: &mut dyn mod_api::ClientHost) {
        RANDOM_ROTATION.store(self.random_rotation.get(), Ordering::Relaxed);
        if let Ok(mut water) = IN_WATER.lock() {
            *water = crate::interact::items_in_water();
        }
    }
    fn game_left(&mut self, _: &Module, _: &mut dyn mod_api::ClientHost) {
        if let Ok(mut items) = ITEMS.lock() {
            items.clear();
        }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Render, "item-physics", "Applies physics to items on the ground."), ItemPhysics::new);
}

impl ItemPhysics {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        ItemPhysics {
            random_rotation: g.add(boolean("random-rotation", "Adds a random rotation to every item.", true)),
        }
    }
}
