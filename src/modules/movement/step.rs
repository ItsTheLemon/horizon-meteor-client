//! `systems.modules.movement.Step`.
use crate::pathing::{self, Assume};
use crate::damage::{self, Raycast};
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{self, Me, Set as Put, look, moved};
use crate::settings::{Setting, Settings, boolean, double, int};
use crate::utils;
use mod_api::ClientHost;

crate::meteor_enum!(
    pub enum ActiveWhen { Always => "Always", Sneaking => "Sneaking", NotSneaking => "NotSneaking" }
);

struct Set {
    height: Setting<f64>,
    active_when: Setting<ActiveWhen>,
    safe_step: Setting<bool>,
    step_health: Setting<i32>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let height = sg_general.add(double("height", "Step height.", 1.25).min(0));
        let active_when = sg_general.add(ActiveWhen::setting("active-when", "Step is active when you meet these requirements.", ActiveWhen::Always));
        let safe_step = sg_general.add(boolean("safe-step", "Doesn't let you step out of a hole if you are low on health or there is a crystal nearby.", false));
        let step_health = sg_general.add(int("step-health", "The health you stop being able to step at.", 5).range(1, 36).slider(1, 36).visible({ let safe_step = safe_step.clone(); move || safe_step.get() }));
        Set { height, active_when, safe_step, step_health }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "step", "Allows you to walk up full blocks instantly."), Step::new);
}

// ---- behaviour
struct Step {
    s: Set,
    prev_step_height: f32,
    prev_path_manager_step: bool,
}

impl Step {
    fn new(settings: &Settings) -> Self {
        Step { s: Set::new(settings), prev_step_height: 0.0, prev_path_manager_step: false }
    }
    fn is_safe(&self, me: Me, bounds: [f64; 6]) -> bool {
        let health = crate::player::total_health(me.host());
        let least = self.s.step_health.get() as f32;
        health > least && f64::from(health) - explosion_damage(me, bounds) > f64::from(least)
    }
    fn is_safer_than_with(&self, me: Me, bounds: [f64; 6], damage: f64) -> bool {
        self.is_safe(me, bounds) || explosion_damage(me, bounds) - damage <= 0.0
    }
    fn max_safe_height(&self, me: Me) -> f64 {
        let max = self.s.height.get();
        if !self.s.safe_step.get() {
            return max;
        }
        let mut h = 0.0;
        let p = me.body();
        let initial = p.bounds();
        let current = explosion_damage(me, initial);
        // all of this is to avoid running into crystals which are behind
        // one block when holding a movement key because standing on the
        // near edge of that block is technically safe
        let [x, _, z] = look(p.yaw, p.pitch);
        let length = (x * x + z * z).sqrt();
        // Vec3.normalize()
        let scale = if length < f64::from(1.0E-5_f32) { 0.0 } else { 1.2 / length };
        let (x_dot, z_dot) = (x * scale, z * scale);
        let [left, forward] = p.move_vector.map(f64::from);
        let input = [forward * x_dot + left * z_dot, 0.0, left * x_dot + forward * z_dot];
        let mut i = 1;
        while f64::from(i) < max {
            let up = moved(initial, [0.0, f64::from(i), 0.0]);
            if !self.is_safer_than_with(me, up, current) || !self.is_safer_than_with(me, moved(up, input), current) {
                return h;
            }
            h += 1.0;
            i += 1;
        }
        if self.is_safer_than_with(me, moved(initial, [0.0, max, 0.0]), current) {
            h = max;
        }
        h
    }
}

/// `getExplosionDamage()` with the player's bounding box at `b`: the box moves, the position does not.
fn explosion_damage(me: Me, b: [f64; 6]) -> f64 {
    let host = me.host();
    let Some(player) = utils::me(host) else { return 0.0 };
    if me.body().instabuild {
        return 0.0;
    }
    let pos = me.body().pos;
    let bounds = [[b[0], b[1], b[2]], [b[3], b[4], b[5]]];
    utils::entities(host)
        .into_iter()
        .filter(|e| utils::kind(host, *e) == "minecraft:end_crystal")
        .filter_map(|e| e.position(host))
        .map(|at| f64::from(damage::explosion_at(host, player, pos, bounds, at, damage::CRYSTAL, &Raycast::default())))
        .reduce(f64::max)
        .unwrap_or(0.0)
}

impl Behaviour for Step {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        if let Some(me) = motion::me() {
            self.prev_step_height = me.attribute("minecraft:step_height") as f32;
        }
        self.prev_path_manager_step = pathing::settings::get(Assume::Step);
        pathing::settings::set(Assume::Step, true);
    }
    fn tick_post(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let Some(me) = motion::me() else { return };
        let work = match self.s.active_when.get() {
            ActiveWhen::Always => true,
            ActiveWhen::Sneaking => me.body().shift,
            ActiveWhen::NotSneaking => !me.body().shift,
        };
        let height = self.max_safe_height(me);
        me.set(Put::StepHeight(if work && height > 0.0 { height } else { f64::from(self.prev_step_height) }));
    }
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        if let Some(me) = motion::me() {
            me.set(Put::StepHeight(f64::from(self.prev_step_height)));
        }
        pathing::settings::set(Assume::Step, self.prev_path_manager_step);
    }
}
