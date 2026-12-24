//! `systems.modules.combat.CrystalAura`.
use super::anti_anvil::is_air;
use super::hole_filler::BLOCK_ITERATOR;
use crate::damage::Raycast;
use crate::game::{self, SwingMode};
use crate::gui::{font::Writer, nametag, render::Renderer};
use crate::module::{Behaviour, Category, Info, Module};
use crate::player::{self, add};
use crate::renderer::{Color, Renderer3D, ShapeMode, col, render_ticking_block, rgba};
use crate::settings::{Keybind, ListOf, Setting, SettingGroup, Settings, boolean, color, double, int, keybind, list};
use crate::{damage, inv, mobs, place, rotations, tick_rate, utils};
use mod_api::{BlockFace, ClientHost, ClipBlock, ClipFluid, DrawContext, EntityRef, EquipmentSlot, GameMode, HostBlockStates, ItemStack};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};

crate::meteor_enum! {
    pub enum YawStepMode { Break => "Break", All => "All" }
}
crate::meteor_enum! {
    pub enum AutoSwitchMode { Normal => "Normal", Silent => "Silent", None => "None" }
}
crate::meteor_enum! {
    pub enum SupportMode { Disabled => "Disabled", Accurate => "Accurate", Fast => "Fast" }
}
crate::meteor_enum! {
    pub enum PauseMode { Both => "Both", Place => "Place", Break => "Break", None => "None" }
}
crate::meteor_enum! {
    pub enum RenderMode { Normal => "Normal", Smooth => "Smooth", Fading => "Fading", Gradient => "Gradient", None => "None" }
}

impl PauseMode {
    fn matches(self, process: PauseMode) -> bool {
        self == process || self == PauseMode::Both
    }
}

const CRYSTAL: &str = "minecraft:end_crystal";
/// `DamageUtils.crystalDamage`'s power.
const POWER: f32 = 12.0;
/// `EventPriority.LOWEST - 666`
const LAST: i32 = -866;
/// The tag of the queued rotation that places; one that attacks has the crystal's id.
const PLACE: i32 = -1;
/// `EquipmentSlotGroup.ARMOR`: an animal's body counts, and is empty on a player.
const ARMOR: [EquipmentSlot; 5] =
    [EquipmentSlot::Feet, EquipmentSlot::Legs, EquipmentSlot::Chest, EquipmentSlot::Head, EquipmentSlot::Body];

thread_local! {
    static SWITCH_TIMER: Cell<i32> = const { Cell::new(0) };
    /// The switch delay while the module is on.
    static SWITCH_DELAY: Cell<Option<i32>> = const { Cell::new(None) };
}

/// `onPacketSend` for a `ServerboundSetCarriedItemPacket`; the module's own swaps send them too.
pub fn carried_item_sent() {
    if let Some(delay) = SWITCH_DELAY.get() {
        SWITCH_TIMER.set(delay);
    }
}

type P = [f64; 3];

/// A `BlockHitResult`.
#[derive(Clone, Copy)]
struct Hit {
    pos: [i32; 3],
    face: [i32; 3],
    point: P,
}

/// What the queued rotation will place: the damage it does, and the support block if one is needed first.
#[derive(Clone, Copy)]
struct Placement {
    hit: Hit,
    damage: f64,
    support: Option<[i32; 3]>,
}

struct CrystalAura {
    target_range: Setting<f64>,
    predict_movement: Setting<bool>,
    min_damage: Setting<f64>,
    max_damage: Setting<f64>,
    anti_suicide: Setting<bool>,
    ignore_nakeds: Setting<bool>,
    rotate: Setting<bool>,
    yaw_step_mode: Setting<YawStepMode>,
    yaw_steps: Setting<f64>,
    entities: Setting<Vec<String>>,
    auto_switch: Setting<AutoSwitchMode>,
    switch_delay: Setting<i32>,
    no_gap_switch: Setting<bool>,
    no_bow_switch: Setting<bool>,
    anti_weakness: Setting<bool>,
    do_place: Setting<bool>,
    place_delay: Setting<i32>,
    place_range: Setting<f64>,
    place_walls_range: Setting<f64>,
    placement112: Setting<bool>,
    support: Setting<SupportMode>,
    support_delay: Setting<i32>,
    face_place: Setting<bool>,
    face_place_health: Setting<f64>,
    face_place_durability: Setting<f64>,
    face_place_armor: Setting<bool>,
    force_face_place: Setting<Keybind>,
    do_break: Setting<bool>,
    break_delay: Setting<i32>,
    smart_delay: Setting<bool>,
    break_range: Setting<f64>,
    break_walls_range: Setting<f64>,
    only_break_own: Setting<bool>,
    break_attempts: Setting<i32>,
    ticks_existed: Setting<i32>,
    attack_frequency: Setting<i32>,
    fast_break: Setting<bool>,
    pause_on_use: Setting<PauseMode>,
    pause_on_mine: Setting<PauseMode>,
    pause_on_lag: Setting<bool>,
    pause_modules: Setting<Vec<String>>,
    pause_health: Setting<f64>,
    swing_mode: Setting<SwingMode>,
    render_mode: Setting<RenderMode>,
    render_place: Setting<bool>,
    place_render_time: Setting<i32>,
    render_break: Setting<bool>,
    break_render_time: Setting<i32>,
    smoothness: Setting<i32>,
    height: Setting<f64>,
    render_time: Setting<i32>,
    shape_mode: Setting<ShapeMode>,
    side_color: Setting<Color>,
    line_color: Setting<Color>,
    render_damage_text: Setting<bool>,
    damage_color: Setting<Color>,
    damage_text_scale: Setting<f64>,

    main_item: String,
    off_item: String,
    break_timer: i32,
    place_timer: i32,
    ticks_passed: i32,
    targets: Vec<EntityRef>,
    eye: P,
    ray: Raycast,
    placed_crystals: HashSet<u32>,
    placing: bool,
    placing_timer: i32,
    placing_crystal: [i32; 3],
    removed: HashSet<u32>,
    attempted_breaks: HashMap<u32, i32>,
    waiting_to_explode: HashMap<u32, i32>,
    attacks: i32,
    best_target: Option<EntityRef>,
    best_target_name: Option<String>,
    best_target_damage: f64,
    best_target_timer: i32,
    did_rotate: bool,
    is_last_rotation_pos: bool,
    last_rotation_pos: P,
    last_yaw: f64,
    last_pitch: f64,
    last_rotation_timer: i32,
    place_render_timer: i32,
    break_render_timer: i32,
    place_render_pos: [i32; 3],
    break_render_pos: [i32; 3],
    /// The low corner of `renderBoxOne`.
    render_box: Option<P>,
    render_damage: f64,
    /// `doPlace` got as far as its block iterator.
    searching: bool,
    pending: Option<Placement>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "crystal-aura", "Automatically places and attacks crystals."),
        CrystalAura::new,
    );
}

fn block_pos(at: P) -> [i32; 3] {
    at.map(|c| c.floor() as i32)
}

fn distance_between_angles(alpha: f64, beta: f64) -> f64 {
    let phi = (beta - alpha).abs() % 360.0;
    if phi > 180.0 { 360.0 - phi } else { phi }
}

/// `Mth.wrapDegrees`
fn wrap_degrees(degrees: f64) -> f64 {
    let d = degrees % 360.0;
    if d >= 180.0 {
        d - 360.0
    } else if d < -180.0 {
        d + 360.0
    } else {
        d
    }
}

/// `String.format("%.1f", value)`: halves go up.
fn one_decimal(value: f64) -> String {
    let tenths = value * 10.0;
    if tenths.fract() == 0.5 { format!("{:.1}", tenths.ceil() / 10.0) } else { format!("{value:.1}") }
}

fn total_health(host: &dyn ClientHost, e: EntityRef) -> f32 {
    mobs::health(host, e).unwrap_or(0.0) + mobs::absorption(host, e)
}

impl CrystalAura {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let sw = settings.group("Switch");
        let pl = settings.group("Place");
        let fp = settings.group("Face Place");
        let br = settings.group("Break");
        let pa = settings.group("Pause");
        let re = settings.group("Render");

        let target_range =
            g.add(double("target-range", "Range in which to target players.", 10.0).min(0).slider_max(16));
        let predict_movement = g.add(boolean("predict-movement", "Predicts target movement.", false));
        let min_damage =
            g.add(double("min-damage", "Minimum damage the crystal needs to deal to your target.", 6.0).min(0));
        let max_damage = g.add(
            double("max-damage", "Maximum damage crystals can deal to yourself.", 6.0).range(0, 36).slider_max(36),
        );
        let anti_suicide =
            g.add(boolean("anti-suicide", "Will not place and break crystals if they will kill you.", true));
        let ignore_nakeds = g.add(boolean("ignore-nakeds", "Ignore players with no items.", false));
        let rotate =
            g.add(boolean("rotate", "Rotates server-side towards the crystals being hit/placed.", true));
        let on = rotate.clone();
        let yaw_step_mode = g.add(
            YawStepMode::setting("yaw-steps-mode", "When to run the yaw steps check.", YawStepMode::Break)
                .visible(move || on.get()),
        );
        let on = rotate.clone();
        let yaw_steps = g.add(
            double("yaw-steps", "Maximum number of degrees its allowed to rotate in one tick.", 180.0)
                .range(1, 180)
                .visible(move || on.get()),
        );
        let entities = g.add(
            list(
                ListOf::EntityType,
                "entities",
                "Entities to attack.",
                &["minecraft:player", "minecraft:warden", "minecraft:wither"],
            )
            .filter(|_, id| utils::is_attackable(id)),
        );

        let auto_switch = sw.add(AutoSwitchMode::setting(
            "auto-switch",
            "Switches to crystals in your hotbar once a target is found.",
            AutoSwitchMode::Normal,
        ));
        let switch_delay = sw.add(
            int("switch-delay", "The delay in ticks to wait to break a crystal after switching hotbar slot.", 0)
                .min(0)
                .on_changed(|v| {
                    if SWITCH_DELAY.get().is_some() {
                        SWITCH_DELAY.set(Some(*v));
                    }
                }),
        );
        let mode = auto_switch.clone();
        let no_gap_switch = sw.add(
            boolean("no-gap-switch", "Won't auto switch if you're holding a gapple.", true)
                .visible(move || mode.get() == AutoSwitchMode::Normal),
        );
        let no_bow_switch = sw.add(boolean("no-bow-switch", "Won't auto switch if you're holding a bow.", true));
        let anti_weakness = sw.add(boolean(
            "anti-weakness",
            "Switches to tools with so you can break crystals with the weakness effect.",
            true,
        ));

        let do_place = pl.add(boolean("place", "If the CA should place crystals.", true));
        let place_delay = pl.add(
            int("place-delay", "The delay in ticks to wait to place a crystal after it's exploded.", 0)
                .min(0)
                .slider_max(20),
        );
        let place_range =
            pl.add(double("place-range", "Range in which to place crystals.", 4.5).min(0).slider_max(6));
        let place_walls_range = pl.add(
            double("walls-range", "Range in which to place crystals when behind blocks.", 4.5).min(0).slider_max(6),
        );
        let placement112 = pl.add(boolean("1.12-placement", "Uses 1.12 crystal placement.", false));
        let support = pl.add(SupportMode::setting(
            "support",
            "Places a support block in air if no other position have been found.",
            SupportMode::Disabled,
        ));
        let mode = support.clone();
        let support_delay = pl.add(
            int("support-delay", "Delay in ticks after placing support block.", 1)
                .min(0)
                .visible(move || mode.get() != SupportMode::Disabled),
        );

        let face_place = fp.add(boolean(
            "face-place",
            "Will face-place when target is below a certain health or armor durability threshold.",
            true,
        ));
        let on = face_place.clone();
        let face_place_health = fp.add(
            double("face-place-health", "The health the target has to be at to start face placing.", 8.0)
                .min(1)
                .slider_min(1)
                .slider_max(36)
                .visible(move || on.get()),
        );
        let on = face_place.clone();
        let face_place_durability = fp.add(
            double("face-place-durability", "The durability threshold percentage to be able to face-place.", 2.0)
                .min(1)
                .slider_min(1)
                .slider_max(100)
                .visible(move || on.get()),
        );
        let on = face_place.clone();
        let face_place_armor = fp.add(
            boolean(
                "face-place-missing-armor",
                "Automatically starts face placing when a target misses a piece of armor.",
                false,
            )
            .visible(move || on.get()),
        );
        let force_face_place =
            fp.add(keybind("force-face-place", "Starts face place when this button is pressed.", Keybind::none()));

        let do_break = br.add(boolean("break", "If the CA should break crystals.", true));
        let break_delay = br.add(
            int("break-delay", "The delay in ticks to wait to break a crystal after it's placed.", 0)
                .min(0)
                .slider_max(20),
        );
        let smart_delay =
            br.add(boolean("smart-delay", "Only breaks crystals when the target can receive damage.", false));
        let break_range =
            br.add(double("break-range", "Range in which to break crystals.", 4.5).min(0).slider_max(6));
        let break_walls_range = br.add(
            double("walls-range", "Range in which to break crystals when behind blocks.", 4.5).min(0).slider_max(6),
        );
        let only_break_own = br.add(boolean("only-own", "Only breaks own crystals.", false));
        let break_attempts = br.add(
            int("break-attempts", "How many times to hit a crystal before stopping to target it.", 2)
                .slider_min(1)
                .slider_max(5),
        );
        let ticks_existed = br.add(
            int(
                "ticks-existed",
                "Amount of ticks a crystal needs to have lived for it to be attacked by CrystalAura.",
                0,
            )
            .min(0),
        );
        let attack_frequency =
            br.add(int("attack-frequency", "Maximum hits to do per second.", 25).min(1).slider(1, 30));
        let fast_break = br.add(boolean(
            "fast-break",
            "Ignores break delay and tries to break the crystal as soon as it's spawned in the world.",
            true,
        ));

        let pause_on_use = pa.add(PauseMode::setting(
            "pause-on-use",
            "Which processes should be paused while using an item.",
            PauseMode::Place,
        ));
        let pause_on_mine = pa.add(PauseMode::setting(
            "pause-on-mine",
            "Which processes should be paused while mining a block.",
            PauseMode::None,
        ));
        let pause_on_lag =
            pa.add(boolean("pause-on-lag", "Whether to pause if the server is not responding.", true));
        let pause_modules = pa.add(list(
            ListOf::Module,
            "pause-modules",
            "Pauses while any of the selected modules are active.",
            &["bed-aura"],
        ));
        let pause_health = pa.add(
            double("pause-health", "Pauses when you go below a certain health.", 5.0).range(0, 36).slider(0, 36),
        );

        let swing_mode = re.add(SwingMode::setting("swing-mode", "How to swing when placing.", SwingMode::Both));
        let render_mode = re.add(RenderMode::setting("render-mode", "The mode to render in.", RenderMode::Normal));
        let is = |wanted: RenderMode| {
            let mode = render_mode.clone();
            move || mode.get() == wanted
        };
        let normal = is(RenderMode::Normal);
        let render_place = re.add(
            boolean("render-place", "Renders a block overlay over the block the crystals are being placed on.", true)
                .visible(normal),
        );
        let (normal, on) = (is(RenderMode::Normal), render_place.clone());
        let place_render_time = re.add(
            int("place-time", "How long to render placements.", 10)
                .min(0)
                .slider_max(20)
                .visible(move || normal() && on.get()),
        );
        let render_break = re.add(
            boolean("render-break", "Renders a block overlay over the block the crystals are broken on.", false)
                .visible(is(RenderMode::Normal)),
        );
        let (normal, on) = (is(RenderMode::Normal), render_break.clone());
        let break_render_time = re.add(
            int("break-time", "How long to render breaking for.", 13)
                .min(0)
                .slider_max(20)
                .visible(move || normal() && on.get()),
        );
        let smoothness = re.add(
            int("smoothness", "How smoothly the render should move around.", 10)
                .min(0)
                .slider_max(20)
                .visible(is(RenderMode::Smooth)),
        );
        let height = re.add(
            double("height", "How tall the gradient should be.", 0.7)
                .min(0)
                .slider_max(1)
                .visible(is(RenderMode::Gradient)),
        );
        let (smooth, fading) = (is(RenderMode::Smooth), is(RenderMode::Fading));
        let render_time = re.add(
            int("render-time", "How long to render placements.", 10)
                .min(0)
                .slider_max(20)
                .visible(move || smooth() || fading()),
        );
        let none = is(RenderMode::None);
        let shape_mode = re.add(
            ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both).visible(move || !none()),
        );
        let (none, shape) = (is(RenderMode::None), shape_mode.clone());
        let side_color = re.add(
            color("side-color", "The side color of the block overlay.", rgba(255, 255, 255, 45))
                .visible(move || shape.get().sides() && !none()),
        );
        let (none, shape) = (is(RenderMode::None), shape_mode.clone());
        let line_color = re.add(
            color("line-color", "The line color of the block overlay.", rgba(255, 255, 255, 255))
                .visible(move || shape.get().lines() && !none()),
        );
        let none = is(RenderMode::None);
        let render_damage_text = re.add(
            boolean("damage", "Renders crystal damage text in the block overlay.", true).visible(move || !none()),
        );
        let (none, on) = (is(RenderMode::None), render_damage_text.clone());
        let damage_color = re.add(
            color("damage-color", "The color of the damage text.", rgba(255, 255, 255, 255))
                .visible(move || !none() && on.get()),
        );
        let (none, on) = (is(RenderMode::None), render_damage_text.clone());
        let damage_text_scale = re.add(
            double("damage-scale", "How big the damage text should be.", 1.25)
                .min(1)
                .slider_max(4)
                .visible(move || !none() && on.get()),
        );

        CrystalAura {
            target_range,
            predict_movement,
            min_damage,
            max_damage,
            anti_suicide,
            ignore_nakeds,
            rotate,
            yaw_step_mode,
            yaw_steps,
            entities,
            auto_switch,
            switch_delay,
            no_gap_switch,
            no_bow_switch,
            anti_weakness,
            do_place,
            place_delay,
            place_range,
            place_walls_range,
            placement112,
            support,
            support_delay,
            face_place,
            face_place_health,
            face_place_durability,
            face_place_armor,
            force_face_place,
            do_break,
            break_delay,
            smart_delay,
            break_range,
            break_walls_range,
            only_break_own,
            break_attempts,
            ticks_existed,
            attack_frequency,
            fast_break,
            pause_on_use,
            pause_on_mine,
            pause_on_lag,
            pause_modules,
            pause_health,
            swing_mode,
            render_mode,
            render_place,
            place_render_time,
            render_break,
            break_render_time,
            smoothness,
            height,
            render_time,
            shape_mode,
            side_color,
            line_color,
            render_damage_text,
            damage_color,
            damage_text_scale,
            main_item: String::new(),
            off_item: String::new(),
            break_timer: 0,
            place_timer: 0,
            ticks_passed: 0,
            targets: Vec::new(),
            eye: [0.0; 3],
            ray: Raycast::default(),
            placed_crystals: HashSet::new(),
            placing: false,
            placing_timer: 0,
            placing_crystal: [0; 3],
            removed: HashSet::new(),
            attempted_breaks: HashMap::new(),
            waiting_to_explode: HashMap::new(),
            attacks: 0,
            best_target: None,
            best_target_name: None,
            best_target_damage: 0.0,
            best_target_timer: 0,
            did_rotate: false,
            is_last_rotation_pos: false,
            last_rotation_pos: [0.0; 3],
            last_yaw: 0.0,
            last_pitch: 0.0,
            last_rotation_timer: 0,
            place_render_timer: 0,
            break_render_timer: 0,
            place_render_pos: [0; 3],
            break_render_pos: [0; 3],
            render_box: None,
            render_damage: 0.0,
            searching: false,
            pending: None,
        }
    }

    fn last_rotation_stop_delay(&self) -> i32 {
        (self.place_delay.get() / 2 + self.break_delay.get() / 2 + 10).max(10)
    }

    fn set_rotation_pos(&mut self, at: P) {
        self.did_rotate = true;
        self.is_last_rotation_pos = true;
        self.last_rotation_pos = at;
        self.last_rotation_timer = 0;
    }

    fn set_rotation(&mut self, yaw: f64, pitch: f64) {
        self.did_rotate = true;
        self.is_last_rotation_pos = false;
        self.last_yaw = yaw;
        self.last_pitch = pitch;
        self.last_rotation_timer = 0;
    }

    // Break

    fn break_best(&mut self, host: &mut dyn ClientHost) {
        if !self.do_break.get()
            || self.break_timer > 0
            || SWITCH_TIMER.get() > 0
            || self.attacks >= self.attack_frequency.get()
            || self.should_pause(host, PauseMode::Break)
        {
            return;
        }
        let mut best_damage = 0.0;
        let mut crystal = None;
        for e in utils::entities(host) {
            let damage = self.break_damage(host, e, true);
            if damage > best_damage {
                best_damage = damage;
                crystal = Some(e);
            }
        }
        if let Some(crystal) = crystal {
            self.break_crystal(host, crystal);
        }
    }

    fn break_damage(&mut self, host: &dyn ClientHost, e: EntityRef, check_age: bool) -> f32 {
        if utils::kind(host, e) != CRYSTAL {
            return 0.0;
        }
        let id = e.id();
        if self.only_break_own.get() && !self.placed_crystals.contains(&id) {
            return 0.0;
        }
        if self.removed.contains(&id) {
            return 0.0;
        }
        if self.attempted_breaks.get(&id).copied().unwrap_or(0) > self.break_attempts.get() {
            return 0.0;
        }
        if check_age && e.tick_count(host).unwrap_or(0) < self.ticks_existed.get() {
            return 0.0;
        }
        let Some(at) = e.position(host) else { return 0.0 };
        let block = block_pos(at);
        if self.is_out_of_range(host, at, block, false) {
            return 0.0;
        }
        let below = add(block, [0, -1, 0]);
        if self.hurts_self(host, at, below) {
            return 0.0;
        }
        let damage = self.damage_to_targets(host, at, below, true, false);
        let minimum =
            if self.should_face_place(host) { self.min_damage.get().min(1.5) } else { self.min_damage.get() };
        if f64::from(damage) < minimum { 0.0 } else { damage }
    }

    /// The damage to the player is over the limit, or deadly.
    fn hurts_self(&mut self, host: &dyn ClientHost, at: P, obsidian: [i32; 3]) -> bool {
        let Some(me) = utils::me(host) else { return true };
        let own = self.crystal_damage(host, me, at, obsidian);
        f64::from(own) > self.max_damage.get() || (self.anti_suicide.get() && own >= player::total_health(host))
    }

    /// `DamageUtils.crystalDamage(target, crystal, predictMovement, obsidianPos)`.
    fn crystal_damage(&mut self, host: &dyn ClientHost, target: EntityRef, at: P, obsidian: [i32; 3]) -> f32 {
        self.ray.obsidian_at(obsidian);
        damage::explosion(host, target, at, POWER, self.predict_movement.get(), &self.ray)
    }

    fn break_crystal(&mut self, host: &mut dyn ClientHost, crystal: EntityRef) {
        let id = crystal.id();
        let Some(at) = crystal.position(host) else { return };
        if self.anti_weakness.get() {
            if let Some(me) = utils::me(host) {
                let weakness = damage::effect(host, me, "minecraft:weakness");
                let strength = damage::effect(host, me, "minecraft:strength");
                let valid = |s: Option<&ItemStack>| damage::attack_with(host, crystal, s) > 0.0;
                if weakness.is_some_and(|w| strength.is_none_or(|s| s <= w)) && !valid(inv::main_hand(host).as_ref()) {
                    let slot = inv::find_in_hotbar(host, &valid).slot;
                    if inv::swap(host, slot, false) {
                        SWITCH_TIMER.set(1);
                    }
                    return;
                }
            }
        }
        if self.rotate.get() {
            // `Target.Feet` is the entity's position
            let (yaw, pitch) = player::angles(host, at);
            if !self.yaw_steps(yaw, pitch) {
                return;
            }
            self.set_rotation_pos(at);
            rotations::rotate_with(yaw, pitch, 50, false, Some(rotations::call("crystal-aura", id as i32)));
        } else {
            self.attack_crystal(host, id);
        }
        self.break_timer = self.break_delay.get();
        self.removed.insert(id);
        *self.attempted_breaks.entry(id).or_insert(0) += 1;
        self.waiting_to_explode.insert(id, 0);
        self.break_render_pos = add(block_pos(at), [0, -1, 0]);
        self.break_render_timer = self.break_render_time.get();
    }

    fn attack_crystal(&mut self, host: &mut dyn ClientHost, id: u32) {
        game::send_attack_packet(host, id);
        game::attack_swing(false, self.swing_mode.get());
        self.attacks += 1;
    }

    // Place

    /// `doPlace` up to its block iterator: whether that runs.
    fn should_search(&mut self, host: &dyn ClientHost) -> bool {
        if !self.do_place.get() || self.place_timer > 0 || self.should_pause(host, PauseMode::Place) {
            return false;
        }
        if !inv::find_item_in_hotbar(host, &[CRYSTAL]).found() {
            return false;
        }
        let holding = |id: &str| self.main_item == id || self.off_item == id;
        if self.auto_switch.get() != AutoSwitchMode::None {
            if self.no_gap_switch.get()
                && self.auto_switch.get() == AutoSwitchMode::Normal
                && self.off_item != CRYSTAL
                && (holding("minecraft:enchanted_golden_apple") || holding("minecraft:golden_apple"))
            {
                return false;
            }
            if self.no_bow_switch.get() && holding("minecraft:bow") {
                return false;
            }
        } else if !holding(CRYSTAL) {
            return false;
        }
        // Check for multiplace
        !utils::entities(host).into_iter().any(|e| self.break_damage(host, e, false) > 0.0)
    }

    /// The block iterator and what follows it.
    fn search(&mut self, host: &mut dyn ClientHost) {
        let mut best_damage = 0.0_f64;
        let mut best = [0; 3];
        let mut is_support = self.support.get() != SupportMode::Disabled;
        let radius = self.place_range.get().ceil() as i32;
        let mut sections: HashMap<[i32; 3], bool> = HashMap::new();
        let view: &dyn ClientHost = host;
        utils::block_iterator(view, radius, radius, |bp, state| {
            let block = state.block().id(view).to_string();
            let has_block = matches!(block.as_str(), "minecraft:bedrock" | "minecraft:obsidian");
            if !has_block && (!is_support || !view.block_states().replaceable(state).unwrap_or(false)) {
                return;
            }
            // Java's block iterator passes over sections of nothing but air
            if !has_block && *sections.entry(bp.map(|c| c >> 4)).or_insert_with_key(|s| only_air(view, *s)) {
                return;
            }
            let above = add(bp, [0, 1, 0]);
            if !is_air(view, above) || (self.placement112.get() && !is_air(view, add(bp, [0, 2, 0]))) {
                return;
            }
            let low = above.map(f64::from);
            let at = [low[0] + 0.5, low[1], low[2] + 0.5];
            if self.is_out_of_range(view, at, above, true) || self.hurts_self(view, at, bp) {
                return;
            }
            let fast = !has_block && self.support.get() == SupportMode::Fast;
            let damage = f64::from(self.damage_to_targets(view, at, bp, false, fast));
            let minimum = self.min_damage.get();
            let minimum = minimum.min(if self.should_face_place(view) { 1.5 } else { minimum });
            if damage < minimum {
                return;
            }
            let tall = if self.placement112.get() { 1.0 } else { 2.0 };
            if self.intersects_with_entities(view, low, [low[0] + 1.0, low[1] + tall, low[2] + 1.0]) {
                return;
            }
            if damage > best_damage || (is_support && has_block) {
                best_damage = damage;
                best = bp;
            }
            if has_block {
                is_support = false;
            }
        });

        if best_damage == 0.0 {
            return;
        }
        let (mut hit, clipped) = place_info(host, best);
        let center: P = std::array::from_fn(|i| f64::from(hit.pos[i]) + 0.5 + f64::from(hit.face[i]) / 2.0);
        if !clipped {
            // Java's own result holds the vector it now overwrites with this point
            hit.point = center;
        }
        let placement = Placement { hit, damage: best_damage, support: is_support.then_some(best) };
        if self.rotate.get() {
            let (yaw, pitch) = player::angles(host, center);
            if self.yaw_step_mode.get() == YawStepMode::Break || self.yaw_steps(yaw, pitch) {
                self.set_rotation_pos(center);
                self.pending = Some(placement);
                rotations::rotate_with(yaw, pitch, 50, false, Some(rotations::call("crystal-aura", PLACE)));
                self.place_timer += self.place_delay.get();
            }
        } else {
            self.place_crystal(host, placement);
            self.place_timer += self.place_delay.get();
        }
    }

    fn place_crystal(&mut self, host: &mut dyn ClientHost, p: Placement) {
        let wanted = if p.support.is_none() { CRYSTAL } else { "minecraft:obsidian" };
        let item = inv::find_item_in_hotbar(host, &[wanted]);
        if !item.found() {
            return;
        }
        let previous = inv::selected(host);
        let switches = self.auto_switch.get() != AutoSwitchMode::None;
        if switches && !item.is_offhand() {
            inv::swap(host, item.slot, false);
        }
        let offhand = item.is_offhand();
        if !offhand && !switches && item.slot != previous {
            return;
        }
        if let Some(block) = p.support {
            place::place_at(host, block, item, None, self.swing_mode.get().client(), true, false);
            self.place_timer += self.support_delay.get();
            if self.support_delay.get() == 0 {
                self.place_crystal(host, Placement { support: None, ..p });
            }
        } else {
            game::send_use_on(p.hit.pos, p.hit.face, p.hit.point, offhand);
            game::interact_swing(offhand, self.swing_mode.get());
            self.placing = true;
            self.placing_timer = 4;
            super::KA_TIMER.set(8);
            self.placing_crystal = add(p.hit.pos, [0, 1, 0]);
            self.place_render_pos = p.hit.pos;
            self.render_damage = p.damage;
            if self.render_mode.get() == RenderMode::Normal {
                self.place_render_timer = self.place_render_time.get();
            } else {
                self.place_render_timer = self.render_time.get();
                if self.render_mode.get() == RenderMode::Fading {
                    render_ticking_block(
                        self.place_render_pos,
                        self.side_color.get(),
                        self.line_color.get(),
                        self.shape_mode.get(),
                        self.render_time.get(),
                    );
                }
            }
        }
        if self.auto_switch.get() == AutoSwitchMode::Silent {
            inv::swap(host, previous, false);
        }
    }

    // Yaw steps

    fn yaw_steps(&mut self, target_yaw: f64, target_pitch: f64) -> bool {
        let steps = self.yaw_steps.get();
        let target_yaw = wrap_degrees(target_yaw) + 180.0;
        let mut yaw = f64::from(game::sent_yaw());
        let server_yaw = wrap_degrees(yaw) + 180.0;
        if distance_between_angles(server_yaw, target_yaw) <= steps {
            return true;
        }
        let near = (target_yaw - server_yaw).abs() < 180.0;
        if (server_yaw < target_yaw) == near {
            yaw += steps;
        } else {
            yaw -= steps;
        }
        self.set_rotation(yaw, target_pitch);
        rotations::rotate(yaw, target_pitch, -100);
        false
    }

    // Face place

    fn should_face_place(&self, host: &dyn ClientHost) -> bool {
        if !self.face_place.get() {
            return false;
        }
        if self.force_face_place.with(Keybind::is_pressed) {
            return true;
        }
        self.targets.iter().any(|&target| {
            f64::from(total_health(host, target)) <= self.face_place_health.get()
                || ARMOR.into_iter().any(|slot| match mobs::equipment(host, target, slot).filter(|s| s.count() > 0) {
                    None => self.face_place_armor.get(),
                    // what takes no damage divides nothing by nothing, and is never below the limit
                    Some(stack) => Some(inv::max_damage(host, &stack)).filter(|m| *m > 0).is_some_and(|max| {
                        let max = f64::from(max as i32);
                        (max - f64::from(stack.damage() as i32)) / max * 100.0 <= self.face_place_durability.get()
                    }),
                })
        })
    }

    // Others

    fn should_pause(&self, host: &dyn ClientHost, process: PauseMode) -> bool {
        if (player::is_using_item(host) || game::use_key()) && self.pause_on_use.get().matches(process) {
            return true;
        }
        if self.pause_on_lag.get() && tick_rate::since_last() >= 1.0 {
            return true;
        }
        if self.pause_modules.with(|names| names.iter().any(|n| crate::modules::is_active(n))) {
            return true;
        }
        if self.pause_on_mine.get().matches(process) && game::is_destroying() {
            return true;
        }
        f64::from(player::total_health(host)) <= self.pause_health.get()
    }

    fn is_out_of_range(&self, host: &dyn ClientHost, at: P, block: [i32; 3], place: bool) -> bool {
        let level = host.client_session().client_level();
        let hit = level.and_then(|l| l.clip(host, self.eye, at, ClipBlock::Collider, ClipFluid::None));
        // a miss names the block of its end
        let end = hit.map_or_else(|| block_pos(at), |h| if h.miss { block_pos(at) } else { h.block });
        let range = match (end != block, place) {
            (true, true) => &self.place_walls_range,
            (true, false) => &self.break_walls_range,
            (false, true) => &self.place_range,
            (false, false) => &self.break_range,
        };
        !player::within_point(host, at, range.get())
    }

    fn nearest_target(&self, host: &dyn ClientHost) -> Option<EntityRef> {
        let mut nearest = None;
        let mut distance = f64::MAX;
        for &target in &self.targets {
            let d = utils::squared_distance_to(host, target);
            if d < distance {
                nearest = Some(target);
                distance = d;
            }
        }
        nearest
    }

    fn damage_to_targets(&mut self, host: &dyn ClientHost, at: P, obsidian: [i32; 3], breaking: bool, fast: bool) -> f32 {
        let smart = self.smart_delay.get() && breaking;
        let hurt = |target: EntityRef| smart && target.hurt_time(host).unwrap_or(0) > 0;
        if fast {
            return match self.nearest_target(host) {
                Some(target) if !hurt(target) => self.crystal_damage(host, target, at, obsidian),
                _ => 0.0,
            };
        }
        let mut damage = 0.0;
        for i in 0..self.targets.len() {
            let target = self.targets[i];
            if hurt(target) {
                continue;
            }
            let dealt = self.crystal_damage(host, target, at, obsidian);
            if f64::from(dealt) > self.best_target_damage {
                self.best_target = Some(target);
                self.best_target_damage = f64::from(dealt);
                self.best_target_timer = 10;
            }
            damage += dealt;
        }
        damage
    }

    fn find_targets(&mut self, host: &dyn ClientHost) {
        self.targets.clear();
        let me = utils::me(host);
        let range = self.target_range.get();
        for e in utils::entities(host) {
            if !mobs::is_living(host, e) {
                continue;
            }
            let kind = utils::kind(host, e);
            if kind == "minecraft:player" {
                // Java also asks for the abilities' `instabuild`, which a client only knows of its own player
                if Some(e) == me {
                    continue;
                }
                if player::is_dead(host, e) || utils::is_friend(host, e) {
                    continue;
                }
                let empty = |s| mobs::equipment(host, e, s).is_none_or(|s| s.count() == 0);
                if self.ignore_nakeds.get()
                    && [EquipmentSlot::OffHand, EquipmentSlot::MainHand].into_iter().chain(ARMOR.into_iter().take(4)).all(empty)
                {
                    continue;
                }
            }
            if !self.entities.with(|v| v.contains(&kind)) {
                continue;
            }
            if utils::squared_distance_to(host, e) > range * range {
                continue;
            }
            self.targets.push(e);
        }
    }

    fn intersects_with_entities(&self, host: &dyn ClientHost, low: P, high: P) -> bool {
        utils::entities_in(host, low, high).into_iter().any(|e| {
            !self.removed.contains(&e.id()) && utils::game_mode(host, e) != Some(GameMode::Spectator)
        })
    }

    fn update_name(&mut self, host: &dyn ClientHost) {
        self.best_target_name = self.best_target.map(|t| utils::entity_name(host, t));
    }

    fn pre_tick(&mut self, host: &mut dyn ClientHost) {
        self.did_rotate = false;
        self.last_rotation_timer += 1;
        if self.placing {
            if self.placing_timer > 0 {
                self.placing_timer -= 1;
            } else {
                self.placing = false;
            }
        }
        let count_down = |timer: &mut i32| *timer -= i32::from(*timer > 0);
        super::KA_TIMER.set((super::KA_TIMER.get() - 1).max(0));
        if self.ticks_passed < 20 {
            self.ticks_passed += 1;
        } else {
            self.ticks_passed = 0;
            self.attacks = 0;
        }
        count_down(&mut self.best_target_timer);
        self.best_target_damage = 0.0;
        count_down(&mut self.break_timer);
        count_down(&mut self.place_timer);
        SWITCH_TIMER.set((SWITCH_TIMER.get() - 1).max(0));
        count_down(&mut self.place_render_timer);
        count_down(&mut self.break_render_timer);
        let id = |s: Option<ItemStack>| s.and_then(|s| inv::id_of(host, s.item())).unwrap_or_default();
        self.main_item = id(inv::main_hand(host));
        self.off_item = id(inv::off_hand(host));
        let removed = &mut self.removed;
        self.waiting_to_explode.retain(|id, ticks| {
            if *ticks > 3 {
                removed.remove(id);
                return false;
            }
            *ticks += 1;
            true
        });
        self.eye = player::eye(host);
        self.find_targets(host);
        if !self.targets.is_empty() {
            if !self.did_rotate {
                self.break_best(host);
            }
            if !self.did_rotate {
                self.searching = self.should_search(host);
            }
        }
    }
}

/// `LevelChunkSection.hasOnlyAir()`.
fn only_air(host: &dyn ClientHost, section: [i32; 3]) -> bool {
    let [x, y, z] = section.map(|c| c << 4);
    (0..4096).all(|i| is_air(host, [x + (i & 15), y + (i >> 8), z + (i >> 4 & 15)]))
}

fn step(face: BlockFace) -> [i32; 3] {
    match face {
        BlockFace::Down => [0, -1, 0],
        BlockFace::Up => [0, 1, 0],
        BlockFace::North => [0, 0, -1],
        BlockFace::South => [0, 0, 1],
        BlockFace::West => [-1, 0, 0],
        _ => [1, 0, 0],
    }
}

/// `getPlaceInfo`, and whether the look met the block itself.
fn place_info(host: &dyn ClientHost, block: [i32; 3]) -> (Hit, bool) {
    let eye = player::eye(host);
    if let Some(level) = host.client_session().client_level() {
        for side in player::DIRECTIONS {
            let end = std::array::from_fn(|i| f64::from(block[i]) + 0.5 + f64::from(side[i]) * 0.5);
            if let Some(h) = level.clip(host, eye, end, ClipBlock::Collider, ClipFluid::None) {
                if !h.miss && h.block == block {
                    return (Hit { pos: block, face: step(h.face), point: h.location }, true);
                }
            }
        }
    }
    let face = if f64::from(block[1]) > eye[1] { [0, -1, 0] } else { [0, 1, 0] };
    (Hit { pos: block, face, point: eye }, false)
}

impl Behaviour for CrystalAura {
    fn on_activate(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.break_timer = 0;
        self.place_timer = 0;
        self.ticks_passed = 0;
        self.placing = false;
        self.placing_timer = 0;
        super::KA_TIMER.set(0);
        self.attacks = 0;
        game::set_sent_yaw(host.local_rotation().map_or(0.0, |r| r[0]));
        self.best_target_damage = 0.0;
        self.best_target_timer = 0;
        self.last_rotation_timer = self.last_rotation_stop_delay();
        self.place_render_timer = 0;
        self.break_render_timer = 0;
        SWITCH_DELAY.set(Some(self.switch_delay.get()));
    }

    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.targets.clear();
        self.placed_crystals.clear();
        self.attempted_breaks.clear();
        self.waiting_to_explode.clear();
        self.removed.clear();
        self.best_target = None;
        self.best_target_name = None;
        self.searching = false;
        self.pending = None;
        super::KA_TIMER.set(0);
        SWITCH_DELAY.set(None);
    }

    fn tick_priorities(&self) -> &'static [i32] {
        &[100, BLOCK_ITERATOR, LAST]
    }

    fn tick_pre_at(&mut self, _m: &Module, host: &mut dyn ClientHost, priority: i32) {
        self.ray = Raycast::default();
        match priority {
            100 => {
                self.searching = false;
                self.pre_tick(host);
            }
            BLOCK_ITERATOR => {
                if std::mem::take(&mut self.searching) {
                    self.search(host);
                }
            }
            _ => {
                if self.rotate.get()
                    && self.last_rotation_timer < self.last_rotation_stop_delay()
                    && !self.did_rotate
                {
                    let (yaw, pitch) = if self.is_last_rotation_pos {
                        player::angles(host, self.last_rotation_pos)
                    } else {
                        (self.last_yaw, self.last_pitch)
                    };
                    rotations::rotate(yaw, pitch, -100);
                }
                self.update_name(host);
            }
        }
    }

    fn entity_added(&mut self, _m: &Module, host: &mut dyn ClientHost, id: u32) {
        let Some(e) = utils::entities(host).into_iter().find(|e| e.id() == id) else { return };
        if utils::kind(host, e) != CRYSTAL {
            return;
        }
        if self.placing && e.position(host).map(block_pos) == Some(self.placing_crystal) {
            self.placing = false;
            self.placing_timer = 0;
            self.placed_crystals.insert(id);
        }
        if self.fast_break.get() && !self.did_rotate && self.attacks < self.attack_frequency.get() {
            self.ray = Raycast::default();
            if f64::from(self.break_damage(host, e, true)) > self.min_damage.get() {
                self.break_crystal(host, e);
            }
        }
    }

    fn entity_removed(&mut self, _m: &Module, _host: &mut dyn ClientHost, id: u32) {
        self.placed_crystals.remove(&id);
        self.removed.remove(&id);
        self.waiting_to_explode.remove(&id);
    }

    fn rotated(&mut self, _m: &Module, host: &mut dyn ClientHost, tag: i32) {
        if tag == PLACE {
            if let Some(p) = self.pending.take() {
                self.place_crystal(host, p);
            }
        } else {
            self.attack_crystal(host, tag as u32);
        }
    }

    fn render_3d(&mut self, _m: &Module, _host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let (side, line, shape) = (self.side_color.get(), self.line_color.get(), self.shape_mode.get());
        let mut r = Renderer3D::default();
        match self.render_mode.get() {
            RenderMode::None | RenderMode::Fading => return,
            RenderMode::Normal => {
                if self.render_place.get() && self.place_render_timer > 0 {
                    r.block(self.place_render_pos, side, line, shape, 0);
                }
                if self.render_break.get() && self.break_render_timer > 0 {
                    r.block(self.break_render_pos, side, line, shape, 0);
                }
            }
            RenderMode::Smooth => {
                if self.place_render_timer <= 0 {
                    return;
                }
                let to = self.place_render_pos.map(f64::from);
                let from = self.render_box.unwrap_or(to);
                let steps = f64::from(self.smoothness.get());
                let at: P = std::array::from_fn(|i| from[i] + (to[i] - from[i]) / steps);
                self.render_box = Some(at);
                r.boxed(at, at.map(|c| c + 1.0), side, line, shape, 0);
            }
            RenderMode::Gradient => {
                if self.place_render_timer <= 0 {
                    return;
                }
                let bottom = rgba(0, 0, 0, 0);
                let [x, y, z] = add(self.place_render_pos, [0, 1, 0]).map(f64::from);
                let (x2, z2, low) = (x + 1.0, z + 1.0, y - self.height.get());
                if shape.sides() {
                    r.quad_horizontal(x, y, z, x2, z2, side);
                    r.gradient_quad_vertical([x, y, z], [x2, low, z], side, bottom);
                    r.gradient_quad_vertical([x, y, z], [x, low, z2], side, bottom);
                    r.gradient_quad_vertical([x2, y, z], [x2, low, z2], side, bottom);
                    r.gradient_quad_vertical([x, y, z2], [x2, low, z2], side, bottom);
                }
                if shape.lines() {
                    r.line([x, y, z], [x2, y, z], line);
                    r.line([x, y, z], [x, y, z2], line);
                    r.line([x2, y, z], [x2, y, z2], line);
                    r.line([x, y, z2], [x2, y, z2], line);
                    for [cx, cz] in [[x, z], [x2, z], [x, z2], [x2, z2]] {
                        r.gradient_line([cx, y, cz], [cx, low, cz], line, bottom);
                    }
                }
            }
        }
        r.flush(&mut *event.draw);
    }

    fn render_2d(&mut self, _m: &Module, host: &dyn ClientHost, draw: &mut dyn DrawContext) {
        if self.render_mode.get() == RenderMode::None || !self.render_damage_text.get() {
            return;
        }
        if self.place_render_timer <= 0 && self.break_render_timer <= 0 {
            return;
        }
        let corner = if self.render_mode.get() == RenderMode::Smooth {
            let Some(corner) = self.render_box else { return };
            corner
        } else {
            self.place_render_pos.map(f64::from)
        };
        let Some(camera) = host.camera() else { return };
        let window = utils::window(host);
        let at = corner.map(|c| c + 0.5);
        let Some((at, scale)) = nametag::to_2d(&camera, window, at, self.damage_text_scale.get(), true) else { return };
        let mut r = Renderer::new();
        nametag::around(&mut r, at, scale, |r| {
            let text = one_decimal(self.render_damage);
            let big = Writer::begin_big(1.0);
            big.render(r, &text, -big.width(&text, false) / 2.0, 0.0, col(self.damage_color.get()), true);
        });
        r.finish(draw, host, crate::gui::gui_scale(host));
    }

    fn info_string(&self) -> Option<String> {
        self.best_target_name.clone().filter(|_| self.best_target_timer > 0)
    }
}
