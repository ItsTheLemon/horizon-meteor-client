//! `systems.modules.movement.speed.Speed`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::modules::world::timer;
use crate::motion::{Body, In, Me, PlayerMove, horizontal_velocity, me, moved};
use crate::settings::{Setting, Settings, boolean, double};
use mod_api::ClientHost;
use std::time::Instant;
use super::anchor;

crate::meteor_enum!(
    pub enum SpeedModes { Strafe => "Strafe", Vanilla => "Vanilla" }
);

#[derive(Clone)]
struct Set {
    speed_mode: Setting<SpeedModes>,
    vanilla_speed: Setting<f64>,
    ncp_speed: Setting<f64>,
    ncp_speed_limit: Setting<bool>,
    timer: Setting<f64>,
    in_liquids: Setting<bool>,
    when_sneaking: Setting<bool>,
    vanilla_on_ground: Setting<bool>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let speed_mode = sg_general.add(SpeedModes::setting("mode", "The method of applying speed.", SpeedModes::Vanilla));
        let vanilla_speed = sg_general.add(double("vanilla-speed", "The speed in blocks per second.", 5.6).min(0).slider_max(20).visible({ let speed_mode = speed_mode.clone(); move || speed_mode.get() == SpeedModes::Vanilla }));
        let ncp_speed = sg_general.add(double("strafe-speed", "The speed.", 1.6).visible({ let speed_mode = speed_mode.clone(); move || speed_mode.get() == SpeedModes::Strafe }).min(0).slider_max(3));
        let ncp_speed_limit = sg_general.add(boolean("speed-limit", "Limits your speed on servers with very strict anticheats.", false).visible({ let speed_mode = speed_mode.clone(); move || speed_mode.get() == SpeedModes::Strafe }));
        let timer = sg_general.add(double("timer", "Timer override.", 1.0).min(0.01).slider_min(0.01).slider_max(10));
        let in_liquids = sg_general.add(boolean("in-liquids", "Uses speed when in lava or water.", false));
        let when_sneaking = sg_general.add(boolean("when-sneaking", "Uses speed when sneaking.", false));
        let vanilla_on_ground = sg_general.add(boolean("only-on-ground", "Uses speed only when standing on a block.", false).visible({ let speed_mode = speed_mode.clone(); move || speed_mode.get() == SpeedModes::Vanilla }));
        Set { speed_mode, vanilla_speed, ncp_speed, ncp_speed_limit, timer, in_liquids, when_sneaking, vanilla_on_ground }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "speed", "Modifies your movement speed when moving on the ground."), Speed::new);
}

// ---- behaviour
/// `SpeedMode`, `modes.Vanilla` and `modes.Strafe`.
struct Current {
    kind: SpeedModes,
    stage: i32,
    distance: f64,
    speed: f64,
    timer: Option<Instant>,
}

impl Current {
    fn new(kind: SpeedModes) -> Self {
        Current { kind, stage: 0, distance: 0.0, speed: 0.2873, timer: None }
    }
    fn reset(&mut self) {
        (self.stage, self.distance, self.speed) = (0, 0.0, 0.2873);
    }
}

fn default_speed(me: Me) -> f64 {
    let mut speed = 0.2873;
    if let Some((amplifier, _)) = me.effect("minecraft:speed") {
        speed *= 1.0 + 0.2 * f64::from(amplifier + 1);
    }
    if let Some((amplifier, _)) = me.effect("minecraft:slowness") {
        speed /= 1.0 + 0.2 * f64::from(amplifier + 1);
    }
    speed
}

/// `Strafe.transformStrafe`.
pub fn transform_strafe(p: &Body, speed: f64) -> [f64; 2] {
    let sign = |v: f32| if v == 0.0 { 0.0 } else { v.signum() };
    let [side, forward] = p.move_vector.map(sign);
    if forward == 0.0 && side == 0.0 {
        return [0.0; 2];
    }
    let mut strafe = 90.0 * side;
    if forward != 0.0 {
        strafe *= forward * 0.5;
    }
    let mut yaw = p.yaw - strafe;
    if forward < 0.0 {
        yaw -= 180.0;
    }
    let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
    [-sin * speed, cos * speed]
}

struct Speed {
    s: Set,
    mode: Current,
}

impl Speed {
    fn new(settings: &Settings) -> Self {
        let s = Set::new(settings);
        let mode = Current::new(s.speed_mode.get());
        Speed { s, mode }
    }
    /// A new mode object when the setting changed (`onSpeedModeChanged`).
    fn current(&mut self) -> &mut Current {
        let kind = self.s.speed_mode.get();
        if self.mode.kind != kind {
            self.mode = Current::new(kind);
        }
        &mut self.mode
    }
    fn stop(&self, me: Me) -> bool {
        let p = me.body();
        p.fall_flying
            || p.climbing
            || me.vehicle().is_some()
            || !self.s.when_sneaking.get() && p.shift
            || self.s.vanilla_on_ground.get() && !p.on_ground && self.s.speed_mode.get() == SpeedModes::Vanilla
            || !self.s.in_liquids.get() && (p.in_water || p.in_lava)
    }
    fn vanilla(&self, me: Me, e: &mut PlayerMove) {
        let [mut x, mut z] = horizontal_velocity(me, self.s.vanilla_speed.get());
        if let Some((amplifier, _)) = me.effect("minecraft:speed") {
            let value = f64::from(amplifier + 1) * 0.205;
            x += x * value;
            z += z * value;
        }
        if let Some(anchor) = anchor::control() {
            [x, z] = anchor;
        }
        let y = e.movement[1];
        e.set(me, [x, y, z]);
    }
    fn strafe(&mut self, me: Me, e: &mut PlayerMove) {
        let p = me.body();
        let base = default_speed(me);
        let (ncp_speed, limit) = (self.s.ncp_speed.get(), self.s.ncp_speed_limit.get());
        let c = &mut self.mode;
        match c.stage {
            0 => {
                if p.is_moving() {
                    c.stage = 1;
                    c.speed = f64::from(1.18_f32) * base - 0.01;
                }
            }
            1 => {
                if p.is_moving() && p.on_ground {
                    let mut hop = 0.40123128;
                    if let Some((amplifier, _)) = me.effect("minecraft:jump_boost") {
                        hop += f64::from((amplifier + 1) as f32 * 0.1);
                    }
                    e.set_y(me, hop);
                    c.speed *= ncp_speed;
                    c.stage = 2;
                }
            }
            2 => {
                c.speed = c.distance - 0.76 * (c.distance - base);
                c.stage = 3;
            }
            _ => {
                if !me.no_collision(moved(p.bounds(), [0.0, p.velocity[1], 0.0])) || p.v_collision && c.stage > 0 {
                    c.stage = 0;
                }
                c.speed = c.distance - c.distance / 159.0;
            }
        }
        c.speed = c.speed.max(base);
        if limit {
            // Java's timer starts at the epoch, so the first check starts it
            let since = |t: Option<Instant>| t.map_or(u128::MAX, |t| t.elapsed().as_millis());
            if since(c.timer) > 2500 {
                c.timer = Some(Instant::now());
            }
            c.speed = c.speed.min(if since(c.timer) > 1250 { 0.44 } else { 0.43 });
        }
        let mut change = transform_strafe(&p, c.speed);
        if let Some(anchor) = anchor::control() {
            change = anchor;
        }
        e.set_xz(me, change[0], change[1]);
    }
}

impl Behaviour for Speed {
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        timer::set_override(timer::OFF);
    }
    fn player_move(&mut self, _: &Module, me: Me, e: &mut PlayerMove) {
        if self.stop(me) {
            return;
        }
        let speed = self.s.timer.get();
        if speed != timer::OFF {
            timer::set_override(if me.body().is_moving() { speed } else { timer::OFF });
        }
        match self.current().kind {
            SpeedModes::Vanilla => self.vanilla(me, e),
            SpeedModes::Strafe => self.strafe(me, e),
        }
    }
    fn tick_pre(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let Some(me) = me() else { return };
        if self.stop(me) {
            return;
        }
        let p = me.body();
        let c = self.current();
        if c.kind == SpeedModes::Strafe {
            let (x, z) = (p.pos[0] - p.old_pos[0], p.pos[2] - p.old_pos[2]);
            c.distance = (x * x + z * z).sqrt();
        }
    }
    fn packet_received(&mut self, _: &Module, _: Me, packet: &mut In) -> bool {
        if matches!(packet, In::Position { .. }) {
            self.current().reset();
        }
        true
    }
    fn info_string(&self) -> Option<String> {
        Some(match self.s.speed_mode.get() {
            SpeedModes::Vanilla => "Vanilla".into(),
            SpeedModes::Strafe => "Strafe".into(),
        })
    }
}
