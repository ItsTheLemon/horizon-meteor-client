//! `systems.modules.movement.LongJump`.
use crate::keys;
use crate::module::{Behaviour, Category, Info, Module};
use crate::modules::world::timer;
use crate::motion::{In, Me, PlayerMove, me, moved};
use crate::settings::{Setting, Settings, boolean, double};
use mod_api::ClientHost;

crate::meteor_enum!(
    pub enum JumpMode { Vanilla => "Vanilla", Burst => "Burst", Glide => "Glide" }
);

#[derive(Clone)]
struct Set {
    jump_mode: Setting<JumpMode>,
    vanilla_boost_factor: Setting<f64>,
    burst_initial_speed: Setting<f64>,
    burst_boost_factor: Setting<f64>,
    only_on_ground: Setting<bool>,
    on_jump: Setting<bool>,
    glide_multiplier: Setting<f64>,
    timer: Setting<f64>,
    auto_disable: Setting<bool>,
    disable_on_rubberband: Setting<bool>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let jump_mode = sg_general.add(JumpMode::setting("mode", "The method of jumping.", JumpMode::Vanilla));
        let vanilla_boost_factor = sg_general.add(double("vanilla-boost-factor", "The amount by which to boost the jump.", 1.261).visible({ let jump_mode = jump_mode.clone(); move || jump_mode.get() == JumpMode::Vanilla }).min(0).slider_max(5));
        let burst_initial_speed = sg_general.add(double("burst-initial-speed", "The initial speed of the runup.", 6.0).visible({ let jump_mode = jump_mode.clone(); move || jump_mode.get() == JumpMode::Burst }).min(0).slider_max(20));
        let burst_boost_factor = sg_general.add(double("burst-boost-factor", "The amount by which to boost the jump.", 2.149).visible({ let jump_mode = jump_mode.clone(); move || jump_mode.get() == JumpMode::Burst }).min(0).slider_max(20));
        let only_on_ground = sg_general.add(boolean("only-on-ground", "Only performs the jump if you are on the ground.", true).visible({ let jump_mode = jump_mode.clone(); move || jump_mode.get() == JumpMode::Burst }));
        let on_jump = sg_general.add(boolean("on-jump", "Whether the player needs to jump first or not.", false).visible({ let jump_mode = jump_mode.clone(); move || jump_mode.get() == JumpMode::Burst }));
        let glide_multiplier = sg_general.add(double("glide-multiplier", "The amount by to multiply the glide velocity.", 1.0).visible({ let jump_mode = jump_mode.clone(); move || jump_mode.get() == JumpMode::Glide }).min(0).slider_max(5));
        let timer = sg_general.add(double("timer", "Timer override.", 1.0).min(0.01).slider_min(0.01));
        let auto_disable = sg_general.add(boolean("auto-disable", "Automatically disabled the module after jumping.", true).visible({ let jump_mode = jump_mode.clone(); move || jump_mode.get() != JumpMode::Vanilla }));
        let disable_on_rubberband = sg_general.add(boolean("disable-on-rubberband", "Disables the module when you get lagged back.", true));
        Set { jump_mode, vanilla_boost_factor, burst_initial_speed, burst_boost_factor, only_on_ground, on_jump, glide_multiplier, timer, auto_disable, disable_on_rubberband }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "long-jump", "Allows you to jump further than normal."), LongJump::new);
}

// ---- behaviour
const MOTION: [f32; 77] = [
    0.4206065, 0.4179245, 0.41525924, 0.41261, 0.409978, 0.407361, 0.404761, 0.402178, 0.399611, 0.39706, 0.394525, 0.392,
    0.3894, 0.38644, 0.383655, 0.381105, 0.37867, 0.37625, 0.37384, 0.37145, 0.369, 0.3666, 0.3642, 0.3618, 0.35945, 0.357,
    0.354, 0.351, 0.348, 0.345, 0.342, 0.339, 0.336, 0.333, 0.33, 0.327, 0.324, 0.321, 0.318, 0.315, 0.312, 0.309, 0.307,
    0.305, 0.303, 0.3, 0.297, 0.295, 0.293, 0.291, 0.289, 0.287, 0.285, 0.283, 0.281, 0.279, 0.277, 0.275, 0.273, 0.271,
    0.269, 0.267, 0.265, 0.263, 0.261, 0.259, 0.257, 0.255, 0.253, 0.251, 0.249, 0.247, 0.245, 0.243, 0.241, 0.239, 0.237,
];
const GLIDE: [f32; 9] = [0.3425, 0.5445, 0.65425, 0.685, 0.675, 0.2, 0.895, 0.719, 0.76];

struct LongJump {
    s: Set,
    stage: i32,
    move_speed: f64,
    jumping: bool,
    air_ticks: i32,
    ground_ticks: i32,
    jumped: bool,
}

impl LongJump {
    fn new(settings: &Settings) -> Self {
        let s = Set::new(settings);
        LongJump { s, stage: 0, move_speed: 0.0, jumping: false, air_ticks: 0, ground_ticks: 0, jumped: false }
    }
}

/// `mc.level.noCollision(box.move(0, y, 0))`: a box alone, no entity.
fn free(me: Me, y: f64) -> bool {
    me.no_collision(moved(me.body().bounds(), [0.0, y, 0.0]))
}

fn dir(me: Me) -> f64 {
    let p = me.body();
    let mut dir = f64::from(p.yaw + if p.zza < 0.0 { 180.0 } else { 0.0 });
    let part = if p.zza < 0.0 { -0.5 } else if p.zza > 0.0 { 0.5 } else { 1.0 };
    if p.xxa > 0.0 {
        dir += -90.0 * part;
    } else if p.xxa < 0.0 {
        dir += 90.0 * part;
    }
    dir
}

fn base_speed(me: Me) -> f64 {
    let mut base = 0.2873;
    if let Some((amplifier, _)) = me.effect("minecraft:speed") {
        base *= 1.0 + 0.2 * f64::from(amplifier + 1);
    }
    base
}

fn set_move_speed(me: Me, e: &mut PlayerMove, speed: f64) {
    let p = me.body();
    let (mut forward, mut strafe, mut yaw) = (f64::from(p.zza), f64::from(p.xxa), p.yaw);
    if p.is_moving() {
        if forward != 0.0 {
            if strafe > 0.0 {
                yaw += if forward > 0.0 { -45.0 } else { 45.0 };
            } else if strafe < 0.0 {
                yaw += if forward > 0.0 { 45.0 } else { -45.0 };
            }
        }
        strafe = 0.0;
        if forward > 0.0 {
            forward = 1.0;
        } else if forward < 0.0 {
            forward = -1.0;
        }
    }
    let (sin, cos) = (f64::from(yaw + 90.0)).to_radians().sin_cos();
    e.set_xz(me, forward * speed * cos + strafe * speed * sin, forward * speed * sin + strafe * speed * cos);
}

impl Behaviour for LongJump {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.stage = 0;
        self.jumping = false;
        self.air_ticks = 0;
        self.ground_ticks = -5;
    }
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        timer::set_override(timer::OFF);
    }
    fn packet_received(&mut self, m: &Module, me: Me, packet: &mut In) -> bool {
        if matches!(packet, In::Position { .. }) && self.s.disable_on_rubberband.get() {
            m.info(me.host(), "Rubberband detected! Disabling...");
            m.queue_toggle();
        }
        true
    }
    fn player_move(&mut self, m: &Module, me: Me, e: &mut PlayerMove) {
        let p = me.body();
        let speed = self.s.timer.get();
        if speed != timer::OFF {
            timer::set_override(if p.is_moving() { speed } else { timer::OFF });
        }
        match self.s.jump_mode.get() {
            JumpMode::Vanilla => {
                if !p.is_moving() || !keys::is_down(keys::JUMP) {
                    return;
                }
                let (z, x) = (dir(me) + 90.0).to_radians().sin_cos();
                if !free(me, p.velocity[1]) || p.v_collision {
                    let f = f64::from(0.29_f32);
                    e.set_xz(me, x * f, z * f);
                }
                if e.movement[1] == 0.333_199_993_634_223_65 {
                    let f = self.s.vanilla_boost_factor.get();
                    e.set_xz(me, x * f, z * f);
                }
            }
            JumpMode::Burst => {
                if self.stage != 0 && !p.on_ground && self.s.auto_disable.get() {
                    self.jumping = true;
                }
                if self.jumping && p.pos[1] - f64::from(p.pos[1] as i32) < 0.01 {
                    self.jumping = false;
                    m.queue_toggle();
                    m.info(me.host(), "Disabling after jump.");
                }
                if self.s.only_on_ground.get() && !p.on_ground && self.stage == 0 {
                    return;
                }
                let (dx, dz) = (p.pos[0] - p.old_pos[0], p.pos[2] - p.old_pos[2]);
                let last = (dx * dx + dz * dz).sqrt();
                let jump = !self.s.on_jump.get() || keys::is_down(keys::JUMP);
                if !p.is_moving() || !jump || p.in_lava || p.in_water {
                    return;
                }
                match self.stage {
                    0 => self.move_speed = base_speed(me) * self.s.burst_initial_speed.get(),
                    1 => {
                        e.set_y(me, 0.42);
                        self.move_speed *= self.s.burst_boost_factor.get();
                    }
                    2 => {
                        let difference = last - base_speed(me);
                        self.move_speed = last - difference;
                    }
                    _ => self.move_speed = last - last / 159.0,
                }
                self.move_speed = base_speed(me).max(self.move_speed);
                set_move_speed(me, e, self.move_speed);
                // the movement may be the velocity itself, so it is read again
                if !p.v_collision && !free(me, me.velocity()[1]) && !free(me, -0.4) {
                    e.set_y(me, -0.001);
                }
                self.stage += 1;
            }
            JumpMode::Glide => {}
        }
    }
    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let Some(me) = me() else { return };
        let p = me.body();
        if self.s.jump_mode.get() != JumpMode::Glide || !p.is_moving() {
            return;
        }
        let forward = if p.zza > 0.0 { 1.0 } else if p.zza < 0.0 { -1.0 } else { 0.0 };
        let (sin, cos) = f64::from(p.yaw + 90.0).to_radians().sin_cos();
        let glide = self.s.glide_multiplier.get();
        let update_y = |y: f64| {
            let v = me.velocity();
            me.set_velocity(v[0], y, v[2]);
        };
        if !p.v_collision && !p.on_ground {
            self.jumped = true;
            self.air_ticks += 1;
            self.ground_ticks = -5;
            let y = p.velocity[1];
            if let Some(f) = usize::try_from(self.air_ticks - 6).ok().and_then(|i| GLIDE.get(i)) {
                update_y(y * f64::from(*f) * glide);
            }
            if y < -0.2 && y > -0.24 {
                update_y(y * 0.7 * glide);
            } else if y < -0.25 && y > -0.32 {
                update_y(y * 0.8 * glide);
            } else if y < -0.35 && y > -0.8 {
                update_y(y * 0.98 * glide);
            }
            let y = me.velocity()[1];
            match usize::try_from(self.air_ticks - 1).ok().and_then(|i| MOTION.get(i)) {
                Some(f) => {
                    let f = forward * f64::from(*f) * 3.0;
                    me.set_velocity(f * cos * glide, y, f * sin * glide);
                }
                None => me.set_velocity(0.0, y, 0.0),
            }
        } else {
            if self.s.auto_disable.get() && self.jumped {
                self.jumped = false;
                m.queue_toggle();
                m.info(host, "Disabling after jump.");
            }
            self.air_ticks = 0;
            self.ground_ticks += 1;
            if self.ground_ticks <= 2 {
                let f = forward * 0.009_999_999_776_482_582;
                me.set_velocity(f * cos * glide, me.velocity()[1], f * sin * glide);
            } else {
                let f = forward * 0.300_000_011_920_928_96;
                me.set_velocity(f * cos * glide, 0.423_999_994_993_209_84, f * sin * glide);
            }
        }
    }
}
