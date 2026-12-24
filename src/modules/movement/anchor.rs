//! `systems.modules.movement.Anchor`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{Me, me};
use crate::settings::{Setting, Settings, boolean, double, int};
use mod_api::ClientHost;

#[derive(Clone)]
struct Set {
    max_height: Setting<i32>,
    min_pitch: Setting<i32>,
    cancel_move: Setting<bool>,
    pull: Setting<bool>,
    pull_speed: Setting<f64>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let max_height = sg_general.add(int("max-height", "The maximum height Anchor will work at.", 10).range(0, 255).slider_max(20));
        let min_pitch = sg_general.add(int("min-pitch", "The minimum pitch at which anchor will work.", 0).range(-90, 90).slider(-90, 90));
        let cancel_move = sg_general.add(boolean("cancel-jump-in-hole", "Prevents you from jumping when Anchor is active and Min Pitch is met.", false));
        let pull = sg_general.add(boolean("pull", "The pull strength of Anchor.", false));
        let pull_speed = sg_general.add(double("pull-speed", "How fast to pull towards the hole in blocks per second.", 0.3).min(0).slider_max(5));
        Set { max_height, min_pitch, cancel_move, pull, pull_speed }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "anchor", "Helps you get into holes by stopping your movement completely over a hole."), Anchor::new);
}

// ---- behaviour
/// `controlMovement`, `deltaX`, `deltaZ`: Speed moves the player this way while the module is on.
pub fn control() -> Option<[f64; 2]> {
    CONTROL.get().filter(|_| super::is_on("anchor"))
}

thread_local! {
    static CONTROL: std::cell::Cell<Option<[f64; 2]>> = const { std::cell::Cell::new(None) };
}

struct Anchor {
    s: Set,
    was_in_hole: bool,
    found_hole: bool,
    hole: [i32; 2],
}

impl Anchor {
    fn new(settings: &Settings) -> Self {
        Anchor { s: Set::new(settings), was_in_hole: false, found_hole: false, hole: [0; 2] }
    }
}

fn is_hole(me: Me, x: i32, y: i32, z: i32) -> bool {
    [[x, y - 1, z], [x + 1, y, z], [x - 1, y, z], [x, y, z + 1], [x, y, z - 1]].iter().all(|&at| {
        matches!(me.block(at).as_str(), "minecraft:bedrock" | "minecraft:obsidian" | "minecraft:crying_obsidian")
    })
}

// `cancelJump` is only asked by ServerPlayerMixin, on the integrated server's own player, whose
// `jumpFromGround` counts a statistic and hunger; nothing on the client reads it.
impl Behaviour for Anchor {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.was_in_hole = false;
        self.hole = [0; 2];
    }
    fn tick_post(&mut self, _: &Module, _: &mut dyn ClientHost) {
        CONTROL.set(None);
        let Some(me) = me() else { return };
        let p = me.body();
        let [x, mut y, z] = p.block_pos();
        if is_hole(me, x, y, z) {
            self.was_in_hole = true;
            self.hole = [x, z];
            return;
        }
        if self.was_in_hole && self.hole == [x, z] {
            return;
        }
        self.was_in_hole = false;
        if f64::from(p.pitch) < f64::from(self.s.min_pitch.get()) {
            return;
        }
        self.found_hole = false;
        for _ in 0..self.s.max_height.get() {
            y -= 1;
            if y <= me.min_y() || me.has_collision([x, y, z]) {
                break;
            }
            if is_hole(me, x, y, z) {
                self.found_hole = true;
                break;
            }
        }
        if self.found_hole {
            let dx = (f64::from(x) + 0.5 - p.pos[0]).clamp(-0.05, 0.05);
            let dz = (f64::from(z) + 0.5 - p.pos[2]).clamp(-0.05, 0.05);
            CONTROL.set(Some([dx, dz]));
            let pull = if self.s.pull.get() { self.s.pull_speed.get() } else { 0.0 };
            me.set_velocity(dx, p.velocity[1] - pull, dz);
        }
    }
}
