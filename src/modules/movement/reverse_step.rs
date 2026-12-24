//! `systems.modules.movement.ReverseStep`.
use crate::keys;
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{Me, me, moved};
use crate::settings::{Setting, Settings, boolean, double};
use mod_api::ClientHost;

#[derive(Clone)]
struct Set {
    fall_speed: Setting<f64>,
    fall_distance: Setting<f64>,
    vehicles: Setting<bool>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let fall_speed = sg_general.add(double("fall-speed", "How fast to fall in blocks per second.", 3.0).min(0));
        let fall_distance = sg_general.add(double("fall-distance", "The maximum fall distance this setting will activate at.", 3.0).min(0));
        let vehicles = sg_general.add(boolean("vehicles", "Whether or not reverse step should affect vehicles.", false));
        Set { fall_speed, fall_distance, vehicles }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "reverse-step", "Allows you to fall down blocks at a greater speed."), ReverseStep::new);
}

// ---- behaviour
struct ReverseStep {
    s: Set,
}

impl ReverseStep {
    fn new(settings: &Settings) -> Self {
        ReverseStep { s: Set::new(settings) }
    }
    /// `!mc.level.noCollision(entity.getBoundingBox().move(..))`.
    fn floor_below(&self, me: Me, bounds: [f64; 6]) -> bool {
        let down = -(self.s.fall_distance.get() + 0.01) as f32;
        !me.no_collision(moved(bounds, [0.0, f64::from(down), 0.0]))
    }
}

fn is_on_bed(me: Me) -> bool {
    let p = me.body();
    let at = p.block_pos();
    let check = |x: i32, z: i32| me.block([at[0] + x, at[1], at[2] + z]).ends_with("_bed");
    let (xa, za) = (p.pos[0] - f64::from(at[0]), p.pos[2] - f64::from(at[2]));
    let (low_x, high_x) = ((0.0..=0.3).contains(&xa), xa >= 0.7);
    let (low_z, high_z) = ((0.0..=0.3).contains(&za), za >= 0.7);
    check(0, 0)
        || low_x && check(-1, 0)
        || high_x && check(1, 0)
        || low_z && check(0, -1)
        || high_z && check(0, 1)
        || low_x && low_z && check(-1, -1)
        || low_x && high_z && check(-1, 1)
        || high_x && low_z && check(1, -1)
        || high_x && high_z && check(1, 1)
}

impl Behaviour for ReverseStep {
    fn tick_post(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let Some(me) = me() else { return };
        let jump = keys::is_down(keys::JUMP);
        match me.vehicle().filter(|_| self.s.vehicles.get()) {
            Some(v) => {
                if v.on_ground && !v.under_water && !v.in_lava && !jump && self.floor_below(me, v.bounds) {
                    me.set_vehicle_velocity([v.velocity[0], -self.s.fall_speed.get(), v.velocity[2]]);
                }
            }
            None => {
                let p = me.body();
                // isSuppressingSlidingDownLadder: Player's, never while flying
                if p.shift && !p.flying || !p.is_moving() {
                    return;
                }
                let can_snap = p.on_ground && !p.under_water && !p.in_lava && !jump && !p.spectator;
                if !is_on_bed(me) && can_snap && self.floor_below(me, p.bounds()) {
                    me.set_velocity_y(-self.s.fall_speed.get());
                }
            }
        }
    }
}
