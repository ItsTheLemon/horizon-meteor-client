//! `systems.modules.render.HandView`. The poses are applied by `mixin/render/hand_*.rs`
//! inside the game's first-person hand renderer and hand tick.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, double, vector3d};
use mod_api::ClientHost;

crate::meteor_enum!(
    pub enum SwingMode { Offhand => "Offhand", Mainhand => "Mainhand", None => "None" }
);

/// Rotation in degrees, scale and position, applied in that order.
pub type Part = [[f32; 3]; 3];

#[derive(Clone, Copy)]
pub struct Config {
    pub old_animations: bool,
    pub skip_swapping: bool,
    pub disable_eating: bool,
    pub sword_slash: bool,
    pub main_swing: f32,
    pub off_swing: f32,
    pub main: Part,
    pub off: Part,
    pub arm: Part,
    /// The server-side yaw and pitch while a module turns the player.
    pub server: Option<(f32, f32)>,
}

thread_local! {
    static STATE: std::cell::Cell<Option<(Config, Option<bool>)>> = const { std::cell::Cell::new(None) };
}

thread_local! {
    static MAIN_SAME: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

thread_local! {
    /// The height a hand's eating animation bobs it by, kept with `disable-eating-animation`:
    /// the Java leaves `applyEatTransform` after that part.
    pub static BOB: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

/// Whether the main hand showed the held stack as this tick's heights were set.
pub fn note_main(same: bool) {
    MAIN_SAME.set(same);
}

pub fn main_same() -> bool {
    MAIN_SAME.get()
}

pub fn config() -> Option<Config> {
    STATE.get().map(|s| s.0)
}

/// `swing-mode`: whether the player's swings go to the off hand, when the module picks one.
pub fn swing_off_hand() -> Option<bool> {
    STATE.get().and_then(|s| s.1)
}

struct PartSettings {
    scale: Setting<[f64; 3]>,
    pos: Setting<[f64; 3]>,
    rot: Setting<[f64; 3]>,
}

impl PartSettings {
    fn get(&self) -> Part {
        let f = |v: [f64; 3]| v.map(|c| c as f32);
        [f(self.rot.get()), f(self.scale.get()), f(self.pos.get())]
    }
}

struct HandView {
    server_rotations: Setting<bool>,
    old_animations: Setting<bool>,
    skip_swapping: Setting<bool>,
    disable_eating: Setting<bool>,
    sword_slash: Setting<bool>,
    swing_mode: Setting<SwingMode>,
    main_swing: Setting<f64>,
    off_swing: Setting<f64>,
    main: PartSettings,
    off: PartSettings,
    arm: PartSettings,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "hand-view", "Alters the way items are rendered in your hands."),
        HandView::new,
    );
}

impl HandView {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let main = settings.group("Main Hand");
        let off = settings.group("Off Hand");
        let arm = settings.group("Arm");
        let server_rotations =
            g.add(boolean("server-rotations", "Makes your hands follow your serverside rotations.", false));
        let old_animations = g.add(boolean("old-animations", "Changes hit animations to those like 1.8", false));
        let skip_swapping = g.add(boolean(
            "skip-swapping-animation",
            "Whether or not to skip the item swapping animation",
            false,
        ));
        let disable_eating = g.add(boolean(
            "disable-eating-animation",
            "Disables the eating animation. Potentially desirable if it goes offscreen.",
            false,
        ));
        let sword_slash = g.add(boolean(
            "sword-slash",
            "Replaces the sword swing animation with the offhand idle animation.",
            false,
        ));
        let swing_mode = g.add(SwingMode::setting(
            "swing-mode",
            "Modifies your client & server hand swinging.",
            SwingMode::None,
        ));
        // As upstream, `swing-speed` changes nothing: its mixin never matches the player.
        g.add(double("swing-speed", "The swing speed of your hands.", 6.0).range(0, 20).slider_max(20));
        let main_swing = g.add(
            double("main-hand-progress", "The swing progress of your main hand.", 0.0).range(0, 1).slider_max(1),
        );
        let off_swing = g.add(
            double("off-hand-progress", "The swing progress of your off hand.", 0.0).range(0, 1).slider_max(1),
        );
        let part = |group: &crate::settings::SettingGroup, what: [&'static str; 3]| PartSettings {
            scale: group.add(vector3d("scale", what[0], [1.0; 3]).slider_max(5).decimal_places(1)),
            pos: group.add(vector3d("position", what[1], [0.0; 3]).slider_min(-3).slider_max(3).decimal_places(1)),
            rot: group.add(vector3d("rotation", what[2], [0.0; 3]).slider_min(-180).slider_max(180).decimal_places(0)),
        };
        let main = part(
            &main,
            ["The scale of your main hand.", "The position of your main hand.", "The rotation of your main hand."],
        );
        let off = part(
            &off,
            ["The scale of your off hand.", "The position of your off hand.", "The rotation of your off hand."],
        );
        let arm = part(&arm, ["", "", ""]);
        HandView {
            server_rotations,
            old_animations,
            skip_swapping,
            disable_eating,
            sword_slash,
            swing_mode,
            main_swing,
            off_swing,
            main,
            off,
            arm,
        }
    }

    fn publish(&self) {
        let config = Config {
            old_animations: self.old_animations.get(),
            skip_swapping: self.skip_swapping.get(),
            disable_eating: self.disable_eating.get(),
            sword_slash: self.sword_slash.get(),
            main_swing: self.main_swing.get() as f32,
            off_swing: self.off_swing.get() as f32,
            main: self.main.get(),
            off: self.off.get(),
            arm: self.arm.get(),
            server: crate::interact::server_rotation().filter(|_| self.server_rotations.get()),
        };
        let swing = match self.swing_mode.get() {
            SwingMode::None => Option::None,
            mode => Some(mode == SwingMode::Offhand),
        };
        STATE.set(Some((config, swing)));
    }
}

impl Behaviour for HandView {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.publish();
    }

    fn tick_post(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.publish();
    }

    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        STATE.set(None);
    }
}
