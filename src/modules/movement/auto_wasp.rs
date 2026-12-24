//! `systems.modules.movement.AutoWasp`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{self, Me, Out, PlayerMove, Set as Put};
use crate::settings::{Setting, Settings, boolean, double, vector3d};
use crate::utils::{self, SortPriority};
use mod_api::{ClientHost, EntityRef, Text};
use std::cell::Cell;

crate::meteor_enum!(
    pub enum Action { TOGGLE => "Toggle module", CHOOSE_NEW_TARGET => "Choose new target", DISCONNECT => "Disconnect" }
);

struct Set {
    horizontal_speed: Setting<f64>,
    vertical_speed: Setting<f64>,
    avoid_landing: Setting<bool>,
    /// Read by the Java too, which then throws its sum away.
    #[allow(dead_code)]
    predict_movement: Setting<bool>,
    only_friends: Setting<bool>,
    action: Setting<Action>,
    offset: Setting<[f64; 3]>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let horizontal_speed = sg_general.add(double("horizontal-speed", "Horizontal elytra speed.", 2.0));
        let vertical_speed = sg_general.add(double("vertical-speed", "Vertical elytra speed.", 3.0));
        let avoid_landing = sg_general.add(boolean("avoid-landing", "Will try to avoid landing if your target is on the ground.", true));
        let predict_movement = sg_general.add(boolean("predict-movement", "Tries to predict the targets position according to their movement.", true));
        let only_friends = sg_general.add(boolean("only-friends", "Will only follow friends.", false));
        let action = sg_general.add(Action::setting("action-on-target-loss", "What to do if you lose the target.", Action::TOGGLE));
        let offset = sg_general.add(vector3d("offset", "How many blocks offset to wasp at from the target.", [0.0, 0.0, 0.0]));
        Set { horizontal_speed, vertical_speed, avoid_landing, predict_movement, only_friends, action, offset }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "auto-wasp", "Wasps for you. Unable to traverse around blocks, assumes a clear straight line to the target."), AutoWasp::new);
}

// ---- behaviour
thread_local! {
    /// `target`, which `.wasp` sets too.
    static TARGET: Cell<Option<EntityRef>> = const { Cell::new(None) };
}
pub fn set_target(target: EntityRef) {
    TARGET.set(Some(target));
}

struct AutoWasp {
    s: Set,
    jump_timer: i32,
    increment_jump_timer: bool,
}

impl AutoWasp {
    fn new(settings: &Settings) -> Self {
        AutoWasp { s: Set::new(settings), jump_timer: 0, increment_jump_timer: false }
    }
    /// `onActivate()`, which a lost target runs again.
    fn choose(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if TARGET.get().is_none_or(|t| removed(host, t)) {
            let me = utils::me(host);
            let good = |e: EntityRef| {
                utils::is_player(host, e)
                    && Some(e) != me
                    && !crate::player::is_dead(host, e)
                    && (!self.s.only_friends.get() || utils::is_friend(host, e))
            };
            TARGET.set(utils::target(host, &good, SortPriority::LowestDistance));
            let Some(target) = TARGET.get() else {
                m.error(host, "No valid targets.");
                m.queue_toggle();
                return;
            };
            let name = utils::entity_name(host, target);
            m.info(host, &format!("{name} set as target."));
        }
        self.jump_timer = 0;
        self.increment_jump_timer = false;
    }
}

fn removed(host: &dyn ClientHost, e: EntityRef) -> bool {
    e.position(host).is_none()
}

/// `Math.signum`: 0 stays 0.
fn signum(v: f64) -> f64 {
    if v == 0.0 { v } else { v.signum() }
}

impl Behaviour for AutoWasp {
    fn on_activate(&mut self, m: &Module, host: &mut dyn ClientHost) {
        self.choose(m, host);
    }
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        TARGET.set(None);
    }
    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        // none was found: the module is about to go off
        let Some(target) = TARGET.get() else { return };
        if removed(host, target) {
            m.warning(host, "Lost target!");
            match self.s.action.get() {
                Action::CHOOSE_NEW_TARGET => {
                    self.choose(m, host);
                    if TARGET.get().is_none_or(|t| removed(host, t)) {
                        return;
                    }
                }
                Action::TOGGLE => {
                    m.queue_toggle();
                    return;
                }
                Action::DISCONNECT => {
                    let _ = host.disconnect(Some(Text::literal("§7[§9Auto Wasp§7] Lost target.")));
                }
            }
        }
        let Some(me) = motion::me() else { return };
        if !me.wears_glider() {
            return;
        }
        if self.increment_jump_timer {
            self.jump_timer += 1;
        }
        let p = me.body();
        if p.fall_flying {
            self.increment_jump_timer = false;
            self.jump_timer = 0;
            return;
        }
        self.increment_jump_timer = true;
        if p.on_ground {
            me.jump();
            return;
        }
        if self.jump_timer >= 4 {
            self.jump_timer = 0;
            me.set(Put::Jumping(false));
            me.set(Put::Sprinting(true));
            me.send(Out::Command { id: p.id, action: motion::START_FALL_FLYING, data: 0 });
        }
    }
    fn player_move(&mut self, _: &Module, me: Me, event: &mut PlayerMove) {
        let p = me.body();
        if !me.wears_glider() || !p.fall_flying {
            return;
        }
        let host = me.host();
        let Some(target) = TARGET.get() else { return };
        let (Some(at), Some(bounds)) = (target.position(host), target.bounding_box(host)) else { return };
        let offset = self.s.offset.get();
        let mut to: [f64; 3] = std::array::from_fn(|i| at[i] + offset[i]);
        if self.s.avoid_landing.get() {
            let d = (bounds[1][0] - bounds[0][0]) / 2.0;
            // S, W, N, E, each with its clockwise neighbour
            for (x, z) in [(-d, d), (-d, -d), (d, -d), (d, d)] {
                let pos = [(to[0] + x).floor() as i32, to[1].floor() as i32 - 1, (to[2] + z).floor() as i32];
                if me.has_collision(pos) && (to[1] - f64::from(pos[1] + 1)).abs() <= 0.25 {
                    to[1] = f64::from(pos[1]) + 1.25;
                    break;
                }
            }
        }
        const LEAST: f64 = 1.0E-5_f32 as f64;
        let [x, y, z]: [f64; 3] = std::array::from_fn(|i| to[i] - p.pos[i]);
        let (ax, az) = (x.abs(), z.abs());
        let diag = if ax > LEAST && az > LEAST { 1.0 / (ax * ax + az * az).sqrt() } else { 0.0 };
        let horizontal = self.s.horizontal_speed.get();
        let along = |dist: f64, abs: f64| {
            if abs <= LEAST {
                return 0.0;
            }
            let vel = if abs < horizontal { dist } else { horizontal * signum(dist) };
            if diag != 0.0 { vel * (abs * diag) } else { vel }
        };
        let vertical = self.s.vertical_speed.get();
        let up = if y.abs() <= LEAST {
            0.0
        } else if y.abs() < vertical {
            y
        } else {
            vertical * signum(y)
        };
        event.set(me, [along(x, ax), up, along(z, az)]);
    }
}
