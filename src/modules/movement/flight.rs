//! `systems.modules.movement.Flight`.
use crate::keys;
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{self, In, Me, Out, me};
use crate::settings::{Setting, Settings, boolean, double, int};
use mod_api::ClientHost;

crate::meteor_enum!(
    pub enum Mode { Abilities => "Abilities", Velocity => "Velocity" }
);
crate::meteor_enum!(
    pub enum AntiKickMode { Normal => "Normal", Packet => "Packet", None => "None" }
);

#[derive(Clone)]
struct Set {
    mode: Setting<Mode>,
    speed: Setting<f64>,
    vertical_speed_match: Setting<bool>,
    no_sneak: Setting<bool>,
    anti_kick_mode: Setting<AntiKickMode>,
    delay: Setting<i32>,
    off_time: Setting<i32>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let sg_anti_kick = settings.group("Anti Kick");
        let mode = sg_general.add(Mode::setting("mode", "The mode for Flight.", Mode::Abilities).on_changed(|_| mode_changed()));
        let speed = sg_general.add(double("speed", "Your speed when flying.", 0.1).min(0.0));
        let vertical_speed_match = sg_general.add(boolean("vertical-speed-match", "Matches your vertical speed to your horizontal speed, otherwise uses vanilla ratio.", false));
        let no_sneak = sg_general.add(boolean("no-sneak", "Prevents you from sneaking while flying.", false).visible({ let mode = mode.clone(); move || mode.get() == Mode::Velocity }));
        let anti_kick_mode = sg_anti_kick.add(AntiKickMode::setting("mode", "The mode for anti kick.", AntiKickMode::Packet));
        let delay = sg_anti_kick.add(int("delay", "The amount of delay, in ticks, between flying down a bit and return to original position", 20).min(1).slider_max(200));
        let off_time = sg_anti_kick.add(int("off-time", "The amount of delay, in ticks, to fly down a bit to reset floating ticks.", 1).min(1).slider(1, 20));
        Set { mode, speed, vertical_speed_match, no_sneak, anti_kick_mode, delay, off_time }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "flight", "FLYYYY! No Fall is recommended with this module."), Flight::new);
}

super::shared!("flight");

// ---- behaviour
/// The most an air tick may fall and still count as floating (the server's check is 0.03125).
const FALL: f64 = 0.03130;

struct Flight {
    s: Set,
    delay_left: i32,
    off_left: i32,
    flip: bool,
    last_yaw: f32,
    last_packet_y: f64,
}

impl Flight {
    fn new(settings: &Settings) -> Self {
        let s = Set::new(settings);
        share(&s);
        let (delay_left, off_left) = (s.delay.get(), s.off_time.get());
        Flight { s, delay_left, off_left, flip: false, last_yaw: 0.0, last_packet_y: f64::MAX }
    }
    fn anti_kick_packet(&mut self, me: Me, packet_y: &mut f64, y: f64) {
        // at most 80 ticks "floating" are allowed, 4 seconds
        if self.delay_left <= 0
            && self.last_packet_y != f64::MAX
            && should_fly_down(y, self.last_packet_y)
            && me.on_air(me.body().bounds())
        {
            *packet_y = self.last_packet_y - FALL;
        } else {
            self.last_packet_y = y;
        }
    }
}

fn should_fly_down(y: f64, last: f64) -> bool {
    y >= last || last - y < FALL
}

fn abilities_off(me: Me) {
    me.set(motion::Set::Flying(false));
    me.set(motion::Set::FlySpeed(0.05));
    if !me.body().instabuild {
        me.set(motion::Set::MayFly(false));
    }
}

/// The mode's `onChanged`.
fn mode_changed() {
    if super::is_on("flight") {
        if let Some(me) = me() {
            abilities_off(me);
        }
    }
}

/// `getFlyingSpeed()`; `None` is Java's -1.
pub fn flying_speed() -> Option<f32> {
    let s = on().filter(|s| s.mode.get() == Mode::Velocity)?;
    let sprinting = crate::motion::body().is_some_and(|p| p.sprinting);
    Some(s.speed.get() as f32 * if sprinting { 15.0 } else { 10.0 })
}
/// `noSneak()`.
pub fn no_sneak() -> bool {
    on().is_some_and(|s| s.mode.get() == Mode::Velocity && s.no_sneak.get())
}

impl Behaviour for Flight {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let Some(me) = me() else { return };
        let p = me.body();
        if self.s.mode.get() == Mode::Abilities && !p.spectator {
            me.set(motion::Set::Flying(true));
            if !p.instabuild {
                me.set(motion::Set::MayFly(true));
            }
        }
    }
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let Some(me) = me() else { return };
        if self.s.mode.get() == Mode::Abilities && !me.body().spectator {
            abilities_off(me);
        }
    }
    fn tick_pre(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let Some(me) = me() else { return };
        let p = me.body();
        let [x, y, z] = p.velocity;
        if p.fall_distance >= 3.0 && p.yaw == self.last_yaw && (x * x + y * y + z * z).sqrt() < 0.003 {
            me.set(motion::Set::Yaw(p.yaw + if self.flip { 1.0 } else { -1.0 }));
            self.flip = !self.flip;
        }
        self.last_yaw = p.yaw;
    }
    fn tick_post(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let Some(me) = me() else { return };
        let (mode, anti_kick) = (self.s.mode.get(), self.s.anti_kick_mode.get());
        if self.delay_left > 0 {
            self.delay_left -= 1;
        }
        if self.off_left <= 0 && self.delay_left <= 0 {
            self.delay_left = self.s.delay.get();
            self.off_left = self.s.off_time.get();
            if anti_kick == AntiKickMode::Packet {
                me.send_position_soon();
            }
        } else if self.delay_left <= 0 {
            let mut done = false;
            if anti_kick == AntiKickMode::Normal {
                if mode == Mode::Abilities {
                    abilities_off(me);
                    done = true;
                }
            } else if anti_kick == AntiKickMode::Packet && self.off_left == self.s.off_time.get() {
                me.send_position_soon();
            }
            self.off_left -= 1;
            if done {
                return;
            }
        }
        if me.body().yaw != self.last_yaw {
            me.set(motion::Set::Yaw(self.last_yaw));
        }
        let speed = self.s.speed.get();
        match mode {
            Mode::Velocity => {
                me.set(motion::Set::Flying(false));
                let step = speed * if self.s.vertical_speed_match.get() { 10.0 } else { 5.0 };
                let mut y = 0.0;
                if keys::is_down(keys::JUMP) {
                    y += step;
                }
                if keys::is_down(keys::SHIFT) {
                    y -= step;
                }
                me.set_velocity(0.0, y, 0.0);
                if self.s.no_sneak.get() {
                    me.set(motion::Set::OnGround(false));
                }
            }
            Mode::Abilities => {
                let p = me.body();
                if p.spectator {
                    return;
                }
                me.set(motion::Set::FlySpeed(speed as f32));
                me.set(motion::Set::Flying(true));
                if !p.instabuild {
                    me.set(motion::Set::MayFly(true));
                }
            }
        }
    }
    fn packet_sending(&mut self, _: &Module, me: Me, packet: &mut Out) -> bool {
        let Out::Move(mv) = packet else { return true };
        if self.s.anti_kick_mode.get() != AntiKickMode::Packet {
            return true;
        }
        if let Some(pos) = &mut mv.pos {
            let y = pos[1];
            self.anti_kick_packet(me, &mut pos[1], y);
            return true;
        }
        // a packet without a position becomes one with it, so that it has a y
        let p = me.body();
        let mut pos = p.pos;
        self.anti_kick_packet(me, &mut pos[1], p.pos[1]);
        // the new packet passes this same event again when it is sent
        let y = pos[1];
        self.anti_kick_packet(me, &mut pos[1], y);
        me.send_move(Some(pos), mv.rot, mv.on_ground, p.h_collision);
        false
    }
    fn packet_received(&mut self, _: &Module, me: Me, packet: &mut In) -> bool {
        let In::Abilities { flags, .. } = packet else { return true };
        if self.s.mode.get() != Mode::Abilities {
            return true;
        }
        // the flight stays as it is; `instabuild` follows the game mode here
        me.set(motion::Set::Invulnerable(*flags & 1 != 0));
        false
    }
}
