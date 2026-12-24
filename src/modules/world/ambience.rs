//! `systems.modules.world.Ambience`. The colours are kept in atomics: they are read by the chunk
//! mesher's threads and the render path.
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, rgba};
use crate::settings::{Setting, Settings, boolean, color};
use mod_api::ClientHost;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// One colour override: 0 for none, else bit 32 and r, g, b, a from the low byte up.
pub struct Override(AtomicU64);

impl Override {
    const fn new() -> Self {
        Override(AtomicU64::new(0))
    }
    fn set(&self, c: Option<Color>) {
        let packed = c.map_or(0, |c| 1 << 32 | u64::from(u32::from_le_bytes([c.r, c.g, c.b, c.a].map(|v| v.clamp(0, 255) as u8))));
        self.0.store(packed, Relaxed);
    }
    pub fn rgba(&self) -> Option<[u8; 4]> {
        let v = self.0.load(Relaxed);
        (v != 0).then(|| (v as u32).to_le_bytes())
    }
    /// 0xRRGGBB.
    pub fn rgb(&self) -> Option<u32> {
        self.rgba().map(|[r, g, b, _]| u32::from_be_bytes([0, r, g, b]))
    }
    pub fn floats(&self) -> Option<[f32; 4]> {
        self.rgba().map(|c| c.map(|v| f32::from(v) / 255.0))
    }
}

pub static END_SKY: Override = Override::new();
pub static SKY: Override = Override::new();
pub static CLOUD: Override = Override::new();
pub static GRASS: Override = Override::new();
pub static FOLIAGE: Override = Override::new();
pub static WATER: Override = Override::new();
pub static FOG: Override = Override::new();
pub static LIGHTNING: Override = Override::new();

struct Ambience {
    end_sky: Setting<bool>,
    custom_sky: Setting<bool>,
    overworld_sky: Setting<Color>,
    nether_sky: Setting<Color>,
    end_sky_color: Setting<Color>,
    custom_cloud: Setting<bool>,
    cloud: Setting<Color>,
    custom_lightning: Setting<bool>,
    lightning: Setting<Color>,
    custom_grass: Setting<bool>,
    grass: Setting<Color>,
    custom_foliage: Setting<bool>,
    foliage: Setting<Color>,
    custom_water: Setting<bool>,
    water: Setting<Color>,
    custom_fog: Setting<bool>,
    fog: Setting<Color>,
    /// The block colours the terrain was last built with.
    built: [Option<[u8; 4]>; 3],
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::World, "ambience", "Change the color of various pieces of the environment."),
        Ambience::new,
    );
}

/// A colour setting shown while its toggle is on.
fn toggled(
    group: &std::rc::Rc<crate::settings::SettingGroup>,
    toggle: &Setting<bool>,
    name: &'static str,
    description: &'static str,
    default: Color,
) -> Setting<Color> {
    let t = toggle.clone();
    group.add(color(name, description, default).visible(move || t.get()))
}

impl Ambience {
    fn new(settings: &Settings) -> Self {
        let s = settings.group("Sky");
        let w = settings.group("World");
        let red = rgba(102, 0, 0, 255);
        let end_sky = s.add(boolean("end-sky", "Makes the sky like the end.", false));
        let custom_sky = s.add(boolean("custom-sky-color", "Whether the sky color should be changed.", false));
        let overworld_sky = toggled(&s, &custom_sky, "overworld-sky-color", "The color of the overworld sky.", rgba(0, 125, 255, 255));
        let nether_sky = toggled(&s, &custom_sky, "nether-sky-color", "The color of the nether sky.", red);
        let end_sky_color = toggled(&s, &custom_sky, "end-sky-color", "The color of the end sky.", rgba(65, 30, 90, 255));
        let custom_cloud = s.add(boolean("custom-cloud-color", "Whether the clouds color should be changed.", false));
        let cloud = toggled(&s, &custom_cloud, "cloud-color", "The color of the clouds.", red);
        let custom_lightning = s.add(boolean("custom-lightning-color", "Whether the lightning color should be changed.", false));
        let lightning = toggled(&s, &custom_lightning, "lightning-color", "The color of the lightning.", red);
        let custom_grass = w.add(boolean("custom-grass-color", "Whether the grass color should be changed.", false));
        let grass = toggled(&w, &custom_grass, "grass-color", "The color of the grass.", red);
        let custom_foliage = w.add(boolean("custom-foliage-color", "Whether the foliage color should be changed.", false));
        let foliage = toggled(&w, &custom_foliage, "foliage-color", "The color of the foliage.", red);
        let custom_water = w.add(boolean("custom-water-color", "Whether the water color should be changed.", false));
        let water = toggled(&w, &custom_water, "water-color", "The color of the water.", red);
        let custom_lava = w.add(boolean("custom-lava-color", "Whether the lava color should be changed. [Not available on official Horizon]", false));
        toggled(&w, &custom_lava, "lava-color", "The color of the lava.", red);
        let custom_fog = w.add(boolean("custom-fog-color", "Whether the fog color should be changed.", false));
        let fog = toggled(&w, &custom_fog, "fog-color", "The color of the fog.", red);
        Ambience {
            end_sky, custom_sky, overworld_sky, nether_sky, end_sky_color, custom_cloud, cloud, custom_lightning,
            lightning, custom_grass, grass, custom_foliage, foliage, custom_water, water,
            custom_fog, fog,
            built: [None; 3],
        }
    }

    fn apply(&mut self, host: &mut dyn ClientHost, active: bool) {
        let pick = |on: &Setting<bool>, c: &Setting<Color>| (active && on.get()).then(|| c.get());
        let dimension = host.client_session().client_level().and_then(|l| l.dimension().id(host)).unwrap_or_default();
        let sky = match dimension.as_str() {
            "minecraft:the_nether" => &self.nether_sky,
            "minecraft:the_end" => &self.end_sky_color,
            _ => &self.overworld_sky,
        };
        END_SKY.set((active && self.end_sky.get()).then(|| rgba(0, 0, 0, 0)));
        SKY.set(pick(&self.custom_sky, sky));
        CLOUD.set(pick(&self.custom_cloud, &self.cloud));
        GRASS.set(pick(&self.custom_grass, &self.grass));
        FOLIAGE.set(pick(&self.custom_foliage, &self.foliage));
        WATER.set(pick(&self.custom_water, &self.water));
        FOG.set(pick(&self.custom_fog, &self.fog));
        LIGHTNING.set(pick(&self.custom_lightning, &self.lightning));
        // the terrain is rebuilt when a block colour changes (`levelExtractor.allChanged`)
        // but not by the steps of a rainbow
        let steady = |o: &Override, c: &Setting<Color>| o.rgba().map(|v| if c.get().rainbow { [1, 0, 0, v[3]] } else { v });
        let built = [steady(&GRASS, &self.grass), steady(&FOLIAGE, &self.foliage), steady(&WATER, &self.water)];
        if built != self.built {
            self.built = built;
            host.refresh_biome_colors();
        }
    }
}

impl Behaviour for Ambience {
    fn on_activate(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.apply(host, true);
    }

    fn on_deactivate(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.apply(host, false);
    }

    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.apply(host, true);
    }

    fn render_3d(&mut self, _: &Module, _: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let Some([r, g, b, _]) = LIGHTNING.rgba() else { return };
        let bolts = BOLTS.with_borrow(Clone::clone);
        if bolts.is_empty() {
            return;
        }
        let mut out = Renderer3D::default();
        for (at, seed) in bolts {
            // `setColor(r, g, b, 0.3F)`
            bolt(&mut out, at, seed, rgba(r.into(), g.into(), b.into(), 76));
        }
        out.flush_tested(&mut *event.draw);
    }

    fn game_left(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        // the next world is built with its biomes' own colours
        self.built = [None; 3];
    }
}

thread_local! {
    /// The lightning bolts in view: where they strike, and their seeds.
    static BOLTS: std::cell::RefCell<Vec<([f64; 3], i64)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The bolts of this frame; true: they are drawn here, in the module's colour.
pub fn set_bolts(bolts: impl Iterator<Item = ([f64; 3], i64)>) -> bool {
    let ours = LIGHTNING.rgba().is_some();
    BOLTS.with_borrow_mut(|b| {
        b.clear();
        if ours {
            b.extend(bolts);
        }
    });
    ours
}

/// `java.util.Random`
struct Random(i64);

impl Random {
    fn new(seed: i64) -> Self {
        Random((seed ^ 0x5_DEEC_E66D) & ((1 << 48) - 1))
    }
    /// `nextInt(bound)` of a bound that is no power of two.
    fn below(&mut self, bound: i32) -> i32 {
        loop {
            self.0 = (self.0.wrapping_mul(0x5_DEEC_E66D).wrapping_add(0xB)) & ((1 << 48) - 1);
            let bits = (self.0 >> 17) as i32;
            let value = bits % bound;
            if bits.wrapping_sub(value).wrapping_add(bound - 1) >= 0 {
                return value;
            }
        }
    }
}

/// `LightningBoltRenderer`: four layers of a trunk and two branches.
fn bolt(out: &mut Renderer3D, at: [f64; 3], seed: i64, color: Color) {
    let mut random = Random::new(seed);
    let (mut xs, mut zs) = ([0f64; 8], [0f64; 8]);
    let (mut x_off, mut z_off) = (0f64, 0f64);
    for i in (0..8).rev() {
        (xs[i], zs[i]) = (x_off, z_off);
        x_off += f64::from(random.below(11) - 5);
        z_off += f64::from(random.below(11) - 5);
    }
    for layer in 0..4 {
        let mut random = Random::new(seed);
        for branch in 0..3usize {
            let start = 7 - branch;
            let end = if branch == 0 { 0 } else { start - 2 };
            let (mut sx, mut sz) = (xs[start] - x_off, zs[start] - z_off);
            for segment in (end..=start).rev() {
                let (ex, ez) = (sx, sz);
                let spread = if branch == 0 { 11 } else { 31 };
                sx += f64::from(random.below(spread) - spread / 2);
                sz += f64::from(random.below(spread) - spread / 2);
                let width = 0.1 + f64::from(layer) * 0.2;
                let (mut top, mut bottom) = (width, width);
                if branch == 0 {
                    top *= segment as f64 * 0.1 + 1.0;
                    bottom *= (segment as f64 - 1.0) * 0.1 + 1.0;
                }
                let y = at[1] + segment as f64 * 16.0;
                for (rx, rz, lx, lz) in [(-1., -1., 1., -1.), (1., -1., 1., 1.), (1., 1., -1., 1.), (-1., 1., -1., -1.)] {
                    let low = |x: f64, z: f64| [at[0] + sx + x * bottom, y, at[2] + sz + z * bottom];
                    let high = |x: f64, z: f64| [at[0] + ex + x * top, y + 16.0, at[2] + ez + z * top];
                    out.quad([low(rx, rz), high(rx, rz), high(lx, lz), low(lx, lz)], color);
                }
            }
        }
    }
}

/// Spruce and birch leaves (`BlockColorsMixin`): their constant colour, or the foliage one.
pub struct Leaves(pub u32);

impl mod_api::BlockTintSource for Leaves {
    fn color(&self, _state: &mod_api::BlockState, _metadata: &dyn mod_api::BlockMetadata) -> u32 {
        FOLIAGE.rgb().unwrap_or(self.0)
    }
}
