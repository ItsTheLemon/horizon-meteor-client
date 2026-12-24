//! `systems.modules.movement.elytrafly.ElytraFly`.
use crate::keys;
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{self, In, Me, Out, PlayerMove, START_FALL_FLYING, Set as Put, direction};
use crate::modules::player::chest_swap;
use crate::settings::{Setting, Settings, boolean, double, int};
use crate::{game, inv, utils};
use mod_api::{ClientHost, ClipBlock, ClipFluid};
use std::cell::Cell;
use std::rc::Rc;

crate::meteor_enum!(
    pub enum ElytraFlightModes { Vanilla => "Vanilla", Packet => "Packet", Pitch40 => "Pitch40", Bounce => "Bounce" }
);
crate::meteor_enum!(
    pub enum LockMode { Smart => "Smart", Simple => "Simple", None => "None" }
);

crate::meteor_enum!(
    pub enum ChestSwapMode { Always => "Always", Never => "Never", WaitForGround => "WaitForGround" }
);
crate::meteor_enum!(
    pub enum AutoPilotMode { Vanilla => "Vanilla", Pitch40 => "Pitch40" }
);

#[derive(Clone)]
struct Set {
    flight_mode: Setting<ElytraFlightModes>,
    auto_take_off: Setting<bool>,
    fall_multiplier: Setting<f64>,
    horizontal_speed: Setting<f64>,
    vertical_speed: Setting<f64>,
    acceleration: Setting<bool>,
    acceleration_step: Setting<f64>,
    acceleration_min: Setting<f64>,
    stop_in_water: Setting<bool>,
    dont_go_into_unloaded_chunks: Setting<bool>,
    auto_hover: Setting<bool>,
    no_crash: Setting<bool>,
    crash_look_ahead: Setting<i32>,
    insta_drop: Setting<bool>,
    pitch40lower_bounds: Setting<f64>,
    pitch40upper_bounds: Setting<f64>,
    pitch40rotation_speed_up: Setting<f64>,
    pitch40rotation_speed_down: Setting<f64>,
    auto_jump: Setting<bool>,
    yaw_lock_mode: Setting<LockMode>,
    yaw: Setting<f64>,
    lock_pitch: Setting<bool>,
    pitch: Setting<f64>,
    restart: Setting<bool>,
    restart_delay: Setting<i32>,
    sprint: Setting<bool>,
    manual_takeoff: Setting<bool>,
    replace: Setting<bool>,
    replace_durability: Setting<i32>,
    chest_swap: Setting<ChestSwapMode>,
    auto_replenish: Setting<bool>,
    replenish_slot: Setting<i32>,
    auto_pilot: Setting<bool>,
    use_fireworks: Setting<bool>,
    auto_pilot_firework_delay: Setting<f64>,
    auto_pilot_minimum_height: Setting<f64>,
}

impl Set {
    fn new(settings: &Settings, changed: &Rc<Cell<bool>>) -> Self {
        let pilot: Rc<std::cell::OnceCell<Setting<bool>>> = Rc::default();
        let sg_general = settings.default_group();
        let sg_inventory = settings.group("Inventory");
        let sg_autopilot = settings.group("Autopilot");
        let flight_mode = sg_general.add(ElytraFlightModes::setting("mode", "The mode of flying.", ElytraFlightModes::Vanilla)
            .on_module_activated({ let changed = changed.clone(); let pilot = pilot.clone(); move |m| on_mode_changed(&m.get(), &changed, &pilot) })
            .on_changed({ let changed = changed.clone(); let pilot = pilot.clone(); move |m| on_mode_changed(m, &changed, &pilot) }));
        let auto_take_off = sg_general.add(boolean("auto-take-off", "Automatically takes off when you hold jump without needing to double jump.", false).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() != ElytraFlightModes::Pitch40 && flight_mode.get() != ElytraFlightModes::Bounce }));
        let fall_multiplier = sg_general.add(double("fall-multiplier", "Controls how fast will you go down naturally.", 0.01).min(0).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() != ElytraFlightModes::Pitch40 && flight_mode.get() != ElytraFlightModes::Bounce }));
        let horizontal_speed = sg_general.add(double("horizontal-speed", "How fast you go forward and backward.", 1.0).min(0).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() != ElytraFlightModes::Pitch40 && flight_mode.get() != ElytraFlightModes::Bounce }));
        let vertical_speed = sg_general.add(double("vertical-speed", "How fast you go up and down.", 1.0).min(0).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() != ElytraFlightModes::Pitch40 && flight_mode.get() != ElytraFlightModes::Bounce }));
        let acceleration = sg_general.add(boolean("acceleration", "", false).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() != ElytraFlightModes::Pitch40 && flight_mode.get() != ElytraFlightModes::Bounce }));
        let acceleration_step = sg_general.add(double("acceleration-step", "", 1.0).min(0.1).max(5).visible({ let flight_mode = flight_mode.clone(); let acceleration = acceleration.clone(); move || flight_mode.get() != ElytraFlightModes::Pitch40 && acceleration.get() && flight_mode.get() != ElytraFlightModes::Bounce }));
        let acceleration_min = sg_general.add(double("acceleration-start", "", 0.0).min(0.1).visible({ let flight_mode = flight_mode.clone(); let acceleration = acceleration.clone(); move || flight_mode.get() != ElytraFlightModes::Pitch40 && acceleration.get() && flight_mode.get() != ElytraFlightModes::Bounce }));
        let stop_in_water = sg_general.add(boolean("stop-in-water", "Stops flying in water.", true).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() != ElytraFlightModes::Bounce }));
        let dont_go_into_unloaded_chunks = sg_general.add(boolean("no-unloaded-chunks", "Stops you from going into unloaded chunks.", true));
        let auto_hover = sg_general.add(boolean("auto-hover", "Automatically hover .3 blocks off ground when holding shift.", false).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() != ElytraFlightModes::Bounce }));
        let no_crash = sg_general.add(boolean("no-crash", "Stops you from going into walls.", false).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() != ElytraFlightModes::Bounce }));
        let crash_look_ahead = sg_general.add(int("crash-look-ahead", "Distance to look ahead when flying.", 5).range(1, 15).slider_min(1).visible({ let no_crash = no_crash.clone(); let flight_mode = flight_mode.clone(); move || no_crash.get() && flight_mode.get() != ElytraFlightModes::Bounce }));
        let insta_drop = sg_general.add(boolean("insta-drop", "Makes you drop out of flight instantly.", false).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() != ElytraFlightModes::Bounce }));
        let pitch40lower_bounds = sg_general.add(double("pitch40-lower-bounds", "The bottom height boundary for pitch40. You must be at least 40 blocks above this boundary when starting the module.\nAfter descending below this boundary you will start pitching upwards.", 180.0).min(-128).slider_max(360).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() == ElytraFlightModes::Pitch40 }));
        let pitch40upper_bounds = sg_general.add(double("pitch40-upper-bounds", "The upper height boundary for pitch40. You must be above this boundary when starting the module.\nWhen ascending above this boundary, if you are not already, you will start pitching downwards.", 220.0).min(-128).slider_max(360).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() == ElytraFlightModes::Pitch40 }));
        let pitch40rotation_speed_up = sg_general.add(double("pitch40-rotate-speed-up", "The speed for pitch rotation upwards (degrees per tick).", 5.45).min(1).slider_max(20).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() == ElytraFlightModes::Pitch40 }));
        let pitch40rotation_speed_down = sg_general.add(double("pitch40-rotate-speed-down", "The speed for pitch rotation downwards (degrees per tick).", 0.90).min(0.5).slider_max(2).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() == ElytraFlightModes::Pitch40 }));
        let auto_jump = sg_general.add(boolean("auto-jump", "Automatically jumps for you.", true).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() == ElytraFlightModes::Bounce }));
        let yaw_lock_mode = sg_general.add(LockMode::setting("yaw-lock", "Whether to enable yaw lock or not", LockMode::Smart).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() == ElytraFlightModes::Bounce }));
        let yaw = sg_general.add(double("yaw", "The yaw angle to look at when using simple rotation lock in bounce mode.", 0.0).range(0, 360).slider(0, 360).visible({ let flight_mode = flight_mode.clone(); let yaw_lock_mode = yaw_lock_mode.clone(); move || flight_mode.get() == ElytraFlightModes::Bounce && yaw_lock_mode.get() == LockMode::Simple }));
        let lock_pitch = sg_general.add(boolean("pitch-lock", "Whether to lock your pitch angle.", true).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() == ElytraFlightModes::Bounce }));
        let pitch = sg_general.add(double("pitch", "The pitch angle to look at when using the bounce mode.", 85.0).range(0, 90).slider(0, 90).visible({ let flight_mode = flight_mode.clone(); let lock_pitch = lock_pitch.clone(); move || flight_mode.get() == ElytraFlightModes::Bounce && lock_pitch.get() }));
        let restart = sg_general.add(boolean("restart", "Restarts flying with the elytra when rubberbanding.", true).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() == ElytraFlightModes::Bounce }));
        let restart_delay = sg_general.add(int("restart-delay", "How many ticks to wait before restarting the elytra again after rubberbanding.", 7).min(0).slider(0, 20).visible({ let flight_mode = flight_mode.clone(); let restart = restart.clone(); move || flight_mode.get() == ElytraFlightModes::Bounce && restart.get() }));
        let sprint = sg_general.add(boolean("sprint-constantly", "Sprints all the time. If turned off, it will only sprint when the player is touching the ground.", true).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() == ElytraFlightModes::Bounce }));
        let manual_takeoff = sg_general.add(boolean("manual-takeoff", "Does not automatically take off.", false).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() == ElytraFlightModes::Bounce }));
        let replace = sg_inventory.add(boolean("elytra-replace", "Replaces broken elytra with a new elytra.", false));
        let replace_durability = sg_inventory.add(int("replace-durability", "The durability threshold your elytra will be replaced at.", 2).slider(1, 500).visible({ let replace = replace.clone(); move || replace.get() }));
        let chest_swap = sg_inventory.add(ChestSwapMode::setting("chest-swap", "Enables ChestSwap when toggling this module.", ChestSwapMode::Never));
        let auto_replenish = sg_inventory.add(boolean("replenish-fireworks", "Moves fireworks into a selected hotbar slot.", false));
        let replenish_slot = sg_inventory.add(int("replenish-slot", "The slot auto move moves fireworks to.", 9).range(1, 9).slider(1, 9).visible({ let auto_replenish = auto_replenish.clone(); move || auto_replenish.get() }));
        let auto_pilot = sg_autopilot.add(boolean("auto-pilot", "Moves forward while elytra flying.", false).visible({ let flight_mode = flight_mode.clone(); move || flight_mode.get() != ElytraFlightModes::Pitch40 && flight_mode.get() != ElytraFlightModes::Bounce }));
        let use_fireworks = sg_autopilot.add(boolean("use-fireworks", "Uses firework rockets every second of your choice.", false).visible({ let auto_pilot = auto_pilot.clone(); let flight_mode = flight_mode.clone(); move || auto_pilot.get() && flight_mode.get() != ElytraFlightModes::Pitch40 && flight_mode.get() != ElytraFlightModes::Bounce }));
        let auto_pilot_firework_delay = sg_autopilot.add(double("firework-delay", "The delay in seconds in between using fireworks if \"Use Fireworks\" is enabled.", 8.0).min(1).slider_max(20).visible({ let use_fireworks = use_fireworks.clone(); let flight_mode = flight_mode.clone(); move || use_fireworks.get() && flight_mode.get() != ElytraFlightModes::Pitch40 && flight_mode.get() != ElytraFlightModes::Bounce }));
        let auto_pilot_minimum_height = sg_autopilot.add(double("minimum-height", "The minimum height for autopilot.", 120.0).min(-128).slider_max(260).visible({ let auto_pilot = auto_pilot.clone(); let flight_mode = flight_mode.clone(); move || auto_pilot.get() && flight_mode.get() != ElytraFlightModes::Pitch40 && flight_mode.get() != ElytraFlightModes::Bounce }));
        let _ = pilot.set(auto_pilot.clone());
        Set { flight_mode, auto_take_off, fall_multiplier, horizontal_speed, vertical_speed, acceleration, acceleration_step, acceleration_min, stop_in_water, dont_go_into_unloaded_chunks, auto_hover, no_crash, crash_look_ahead, insta_drop, pitch40lower_bounds, pitch40upper_bounds, pitch40rotation_speed_up, pitch40rotation_speed_down, auto_jump, yaw_lock_mode, yaw, lock_pitch, pitch, restart, restart_delay, sprint, manual_takeoff, replace, replace_durability, chest_swap, auto_replenish, replenish_slot, auto_pilot, use_fireworks, auto_pilot_firework_delay, auto_pilot_minimum_height }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "elytra-fly", "Gives you more control over your elytra."), ElytraFly::new);
}

// ---- behaviour
super::shared!("elytra-fly");

const CHEST: i32 = 38;
const ELYTRA: &str = "minecraft:elytra";
const ROCKET: &str = "minecraft:firework_rocket";

/// `onModeChanged`: the new mode object is made by the module as soon as it runs.
fn on_mode_changed(mode: &ElytraFlightModes, changed: &Cell<bool>, pilot: &std::cell::OnceCell<Setting<bool>>) {
    changed.set(true);
    if let (ElytraFlightModes::Pitch40, Some(auto_pilot)) = (mode, pilot.get()) {
        auto_pilot.set(false); // Pitch 40 is an autopilot of its own
    }
}

thread_local! {
    /// LivingEntityMixin's `previousElytra`.
    static PREVIOUS: Cell<bool> = const { Cell::new(false) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static RECAST: Cell<bool> = const { Cell::new(false) };
    /// `staticGroundListener`, `staticInstadropListener`: on the event bus, whatever the module does.
    static GROUND: Cell<bool> = const { Cell::new(false) };
    static DROP: Cell<bool> = const { Cell::new(false) };
}

fn wears_elytra(host: &dyn ClientHost) -> bool {
    inv::is(host, inv::stack(host, CHEST).as_ref(), ELYTRA)
}

/// `canPacketEfly()`.
fn can_packet_efly(on_ground: bool) -> bool {
    !on_ground
        && on().is_some_and(|s| s.flight_mode.get() == ElytraFlightModes::Packet)
        && motion::me().is_some_and(Me::wears_glider)
}

/// `isFallFlying()` as LivingEntityMixin leaves it. The player's state asks this too, so what is asked
/// from in here gets the game's own answer.
pub fn gliding(real: bool, on_ground: bool) -> bool {
    if on().is_none() {
        PREVIOUS.set(real);
        return real;
    }
    if BUSY.replace(true) {
        return real;
    }
    let mut elytra = real || can_packet_efly(on_ground);
    if PREVIOUS.replace(elytra) && !elytra {
        if let Some(s) = on().filter(|s| s.flight_mode.get() == ElytraFlightModes::Bounce) {
            elytra = motion::me().is_some_and(|me| recast_elytra(&s, me));
        }
    }
    BUSY.set(false);
    elytra
}
/// Whether the last answer raised the player's own flag.
pub fn recast() -> bool {
    RECAST.replace(false)
}

/// `Bounce.recastElytra`.
fn recast_elytra(s: &Set, me: Me) -> bool {
    if !check_conditions(me) || !me.body().glider {
        return false;
    }
    RECAST.set(true);
    start_fall_flying(s, me);
    true
}

/// `Bounce.checkConditions`.
fn check_conditions(me: Me) -> bool {
    let p = me.body();
    let host = me.host();
    let tag = |t| me.state(p.block_pos()).is_some_and(|b| host.block_in_tag(b.block(), t) == Some(true));
    let climbing = tag("minecraft:climbable") && !tag("minecraft:can_glide_through");
    !p.flying && !p.passenger && !climbing && !p.in_water && p.levitation.is_none()
}

/// Sends START_FALL_FLYING, with what `Bounce.onPacketSend` does to it: the module does not hear its own packets.
fn start_fall_flying(s: &Set, me: Me) {
    if s.flight_mode.get() == ElytraFlightModes::Bounce && !s.sprint.get() {
        me.set(Put::Sprinting(true));
    }
    me.command(START_FALL_FLYING);
}

/// Whether one of the two listeners waits.
pub fn listening() -> bool {
    GROUND.get() || DROP.get()
}
/// `chestSwapGroundListener`.
pub fn on_player_move(me: Me) {
    if GROUND.get() && me.body().on_ground && wears_elytra(me.host()) {
        chest_swap::swap(me.host());
        GROUND.set(false);
    }
}
/// `onInstadropTick`.
pub fn on_tick_post() {
    if !DROP.get() {
        return;
    }
    if let Some(me) = motion::me().filter(|me| me.body().fall_flying) {
        me.set_velocity(0.0, 0.0, 0.0);
        me.send_move(None, None, true, me.body().h_collision);
    } else {
        DROP.set(false);
    }
}

/// `ElytraFlightMode` and its four kinds.
struct Mode {
    kind: ElytraFlightModes,
    last_jump_pressed: bool,
    increment_jump_timer: bool,
    last_forward_pressed: bool,
    jump_timer: i32,
    vel: [f64; 3],
    ticks_left: f64,
    forward: [f64; 2],
    right: [f64; 2],
    acceleration: f64,
    // Bounce
    rubberbanded: bool,
    tick_delay: i32,
    prev_fov: f64,
    // Pitch40
    pitching_down: bool,
    pitch: f32,
}

impl Mode {
    fn new(s: &Set) -> Self {
        Mode {
            kind: s.flight_mode.get(),
            last_jump_pressed: false,
            increment_jump_timer: false,
            last_forward_pressed: false,
            jump_timer: 0,
            vel: [0.0; 3],
            ticks_left: 0.0,
            forward: [0.0; 2],
            right: [0.0; 2],
            acceleration: 0.0,
            rubberbanded: false,
            tick_delay: s.restart_delay.get(),
            prev_fov: 0.0,
            pitching_down: true,
            pitch: 0.0,
        }
    }
    fn is(&self, kind: ElytraFlightModes) -> bool {
        self.kind == kind
    }

    /// `ElytraFlightMode.onTick`.
    fn on_tick(&mut self, s: &Set, host: &mut dyn ClientHost) {
        if s.auto_replenish.get() {
            let fireworks = inv::find_item(host, &[ROCKET]);
            if fireworks.found() && !fireworks.is_hotbar() {
                inv::move_(host, fireworks.slot, s.replenish_slot.get() - 1);
            }
        }
        if s.replace.get() {
            let good = |host: &dyn ClientHost, stack: &mod_api::ItemStack| {
                inv::durability_left(host, stack).unwrap_or(0) > s.replace_durability.get()
            };
            let chest = inv::stack(host, CHEST).filter(|c| inv::is(host, Some(c), ELYTRA));
            if chest.is_some_and(|c| !good(host, &c)) {
                let elytra = inv::find(host, &|i| i.is_some_and(|i| good(host, i) && inv::is(host, Some(i), ELYTRA)));
                if elytra.found() {
                    inv::move_(host, elytra.slot, CHEST);
                }
            }
        }
    }

    fn auto_takeoff(&mut self, s: &Set, me: Me) {
        if self.is(ElytraFlightModes::Pitch40) {
            return;
        }
        if self.increment_jump_timer {
            self.jump_timer += 1;
        }
        let jump_pressed = keys::is_down(keys::JUMP);
        let mode = s.flight_mode.get();
        if (s.auto_take_off.get() && mode != ElytraFlightModes::Pitch40 && mode != ElytraFlightModes::Bounce)
            || (!s.manual_takeoff.get() && mode == ElytraFlightModes::Bounce) && jump_pressed
        {
            if !self.last_jump_pressed && !me.body().fall_flying {
                self.jump_timer = 0;
                self.increment_jump_timer = true;
            }
            if self.jump_timer >= 8 {
                self.jump_timer = 0;
                self.increment_jump_timer = false;
                me.set(Put::Jumping(false));
                me.set(Put::Sprinting(true));
                me.jump();
                start_fall_flying(s, me);
            }
        }
        self.last_jump_pressed = jump_pressed;
    }

    fn handle_autopilot(&mut self, s: &Set, me: Me) {
        if self.is(ElytraFlightModes::Pitch40) || !me.body().fall_flying {
            return;
        }
        if s.auto_pilot.get()
            && me.body().pos[1] > s.auto_pilot_minimum_height.get()
            && s.flight_mode.get() != ElytraFlightModes::Bounce
        {
            keys::set_down(keys::UP, true);
            self.last_forward_pressed = true;
        }
        if s.use_fireworks.get() {
            if self.ticks_left <= 0.0 {
                self.ticks_left = s.auto_pilot_firework_delay.get() * 20.0;
                let host = me.host();
                let item = inv::find_item_in_hotbar(host, &[ROCKET]);
                if !item.found() {
                    return;
                }
                if item.is_offhand() {
                    game::use_item(true);
                    game::interact_swing(true, game::SwingMode::Both);
                } else {
                    inv::swap(host, item.slot, true);
                    game::use_item(false);
                    game::interact_swing(false, game::SwingMode::Both);
                    inv::swap_back(host);
                }
            }
            self.ticks_left -= 1.0;
        }
    }

    fn handle_horizontal_speed(&mut self, s: &Set, movement: [f64; 3]) {
        if self.is(ElytraFlightModes::Pitch40) {
            [self.vel[0], self.vel[2]] = [movement[0], movement[2]];
            return;
        }
        let speed = if s.acceleration.get() { self.acceleration } else { s.horizontal_speed.get() };
        let (forward, right) = (self.forward, self.right);
        let mut add = |d: [f64; 2], sign: f64| {
            self.vel[0] += sign * (d[0] * speed * 10.0);
            self.vel[2] += sign * (d[1] * speed * 10.0);
        };
        let (mut a, mut b) = (false, false);
        if keys::is_down(keys::UP) {
            add(forward, 1.0);
            a = true;
        } else if keys::is_down(keys::DOWN) {
            add(forward, -1.0);
            a = true;
        }
        if keys::is_down(keys::RIGHT) {
            add(right, 1.0);
            b = true;
        } else if keys::is_down(keys::LEFT) {
            add(right, -1.0);
            b = true;
        }
        if a && b {
            let diagonal = 1.0 / 2.0_f64.sqrt();
            self.vel[0] *= diagonal;
            self.vel[2] *= diagonal;
        }
    }

    fn handle_vertical_speed(&mut self, s: &Set) {
        if self.is(ElytraFlightModes::Pitch40) {
            return;
        }
        if keys::is_down(keys::JUMP) {
            self.vel[1] += 0.5 * s.vertical_speed.get();
        } else if keys::is_down(keys::SHIFT) {
            self.vel[1] -= 0.5 * s.vertical_speed.get();
        }
    }

    fn handle_fall_multiplier(&mut self, s: &Set) {
        if self.is(ElytraFlightModes::Pitch40) {
            return;
        }
        if self.vel[1] < 0.0 {
            self.vel[1] *= s.fall_multiplier.get();
        } else if self.vel[1] > 0.0 {
            self.vel[1] = 0.0;
        }
    }

    fn handle_acceleration(&mut self, s: &Set, me: Me) {
        if s.acceleration.get() {
            if !me.body().is_moving() {
                self.acceleration = 0.0;
            }
            self.acceleration = (self.acceleration + s.acceleration_min.get() + s.acceleration_step.get() * 0.1)
                .min(s.horizontal_speed.get());
        } else {
            self.acceleration = 0.0;
        }
    }

    /// Bounce's `getYawDirection`.
    fn yaw_direction(s: &Set, me: Me) -> f32 {
        match s.yaw_lock_mode.get() {
            LockMode::None => me.body().yaw,
            LockMode::Smart => ((f64::from((me.body().yaw + 1.0) / 45.0) + 0.5).floor() as f32) * 45.0,
            LockMode::Simple => s.yaw.get() as f32,
        }
    }

    fn bounce_tick(&mut self, s: &Set, me: Me) {
        if keys::is_down(keys::JUMP) && !me.body().fall_flying && !s.manual_takeoff.get() {
            start_fall_flying(s, me);
        }
        // Make sure all the conditions are met (player has an elytra, isn't in water, etc)
        if !check_conditions(me) {
            return;
        }
        if !self.rubberbanded {
            if self.prev_fov != 0.0 && !s.sprint.get() {
                me.set_fov_effect_scale(0.0); // This stops the FOV effects from constantly going on and off.
            }
            if s.auto_jump.get() {
                keys::set_down(keys::JUMP, true);
            }
            keys::set_down(keys::UP, true);
            me.set(Put::Yaw(Self::yaw_direction(s, me)));
            if s.lock_pitch.get() {
                me.set(Put::Pitch(s.pitch.get() as f32));
            }
        }
        if !s.sprint.get() {
            // Sprinting all the time (when not on ground) makes it rubberband on certain anticheats.
            let p = me.body();
            me.set(Put::Sprinting(if p.fall_flying { p.on_ground } else { true }));
        }
        // Rubberbanding
        if self.rubberbanded && s.restart.get() {
            if self.tick_delay > 0 {
                self.tick_delay -= 1;
            } else {
                start_fall_flying(s, me);
                self.rubberbanded = false;
                self.tick_delay = s.restart_delay.get();
            }
        }
    }

    fn packet_tick(&mut self, s: &Set, me: Me) {
        let p = me.body();
        if !wears_elytra(me.host()) || p.fall_distance <= 0.2 || keys::is_down(keys::SHIFT) {
            return;
        }
        // The Java adds the keys' speeds to a constant vector and drops the results: it stays zero.
        me.set_velocity(0.0, 0.0, 0.0);
        start_fall_flying(s, me);
        // onPacketSend, before the movement packet
        start_fall_flying(s, me);
        me.send_move(None, None, true, me.body().h_collision);
    }

    fn pitch40_tick(&mut self, s: &Set, me: Me) {
        // When descending, look at 37.72 deg
        // When ascending, look up at -54.77 at 5.45 degree/tick, then lower at 0.90 deg/tick until at 37.72
        let y = me.body().pos[1];
        if self.pitching_down && y <= s.pitch40lower_bounds.get() {
            self.pitching_down = false;
        } else if !self.pitching_down && y >= s.pitch40upper_bounds.get() {
            self.pitching_down = true;
        }
        let rand_pitch = |pitch: f32, bound: f32| (f64::from(pitch) + f64::from(bound) * (utils::random() - 0.5)) as f32;
        if !self.pitching_down {
            // Pitch upwards
            self.pitch -= rand_pitch(s.pitch40rotation_speed_up.get() as f32, 1.0);
            if self.pitch < -54.77 {
                self.pitch = -54.77;
                self.pitching_down = true;
            }
        } else if self.pitch < 37.72 {
            // Pitch downwards
            self.pitch += rand_pitch(s.pitch40rotation_speed_down.get() as f32, 0.50);
        }
        me.set(Put::Pitch(self.pitch));
    }

    fn on_deactivate(&mut self, s: &Set, me: Me) {
        match self.kind {
            ElytraFlightModes::Packet => {
                me.set(Put::Flying(false));
                me.set(Put::MayFly(false));
            }
            ElytraFlightModes::Bounce => {
                keys::set_down(keys::UP, false);
                if s.auto_jump.get() {
                    keys::set_down(keys::JUMP, false);
                }
                self.rubberbanded = false;
                if self.prev_fov != 0.0 && !s.sprint.get() {
                    me.set_fov_effect_scale(self.prev_fov);
                }
            }
            _ => {}
        }
    }
}

struct ElytraFly {
    s: Set,
    changed: Rc<Cell<bool>>,
    mode: Mode,
}

impl ElytraFly {
    fn new(settings: &Settings) -> Self {
        let changed = Rc::new(Cell::new(false));
        let s = Set::new(settings, &changed);
        share(&s);
        let mode = Mode::new(&s);
        ElytraFly { s, changed, mode }
    }
    /// `currentMode = new ...` of `onModeChanged`.
    fn settle(&mut self) {
        if self.changed.replace(false) {
            self.mode = Mode::new(&self.s);
        }
    }
    fn bounce(&self) -> bool {
        self.s.flight_mode.get() == ElytraFlightModes::Bounce
    }
}

impl Behaviour for ElytraFly {
    fn on_activate(&mut self, m: &Module, host: &mut dyn ClientHost) {
        self.settle();
        let Some(me) = motion::me() else { return };
        let mut active = true;
        // currentMode.onActivate()
        match self.mode.kind {
            ElytraFlightModes::Pitch40 => {
                let y = me.body().pos[1];
                if y < self.s.pitch40upper_bounds.get() {
                    m.error(host, "Player must be above upper bounds!");
                    active = false;
                } else if y - 40.0 < self.s.pitch40lower_bounds.get() {
                    m.error(host, "Player must be at least 40 blocks above the lower bounds!");
                    active = false;
                }
                if !active {
                    m.queue_toggle();
                }
                self.mode.pitch = 37.72;
            }
            ElytraFlightModes::Bounce => self.mode.prev_fov = me.fov_effect_scale(),
            _ => {
                self.mode.last_jump_pressed = false;
                self.mode.jump_timer = 0;
                self.mode.ticks_left = 0.0;
                self.mode.acceleration = 0.0;
            }
        }
        if self.s.chest_swap.get() != ChestSwapMode::Never && !wears_elytra(host) && active {
            chest_swap::swap(host);
        }
    }

    fn on_deactivate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        self.settle();
        let Some(me) = motion::me() else { return };
        if self.s.auto_pilot.get() {
            keys::set_down(keys::UP, false);
        }
        match self.s.chest_swap.get() {
            ChestSwapMode::Always if wears_elytra(host) => chest_swap::swap(host),
            ChestSwapMode::WaitForGround => GROUND.set(true),
            _ => {}
        }
        if me.body().fall_flying && self.s.insta_drop.get() {
            DROP.set(true);
        }
        self.mode.on_deactivate(&self.s, me);
    }

    fn player_move(&mut self, _: &Module, me: Me, e: &mut PlayerMove) {
        self.settle();
        if !me.wears_glider() {
            return;
        }
        let bounce = self.bounce();
        let (s, mode) = (&self.s, &mut self.mode);
        mode.auto_takeoff(s, me);
        e.follow(me);

        if me.body().fall_flying {
            if !bounce {
                mode.vel = [0.0, e.movement[1], 0.0];
                let yaw = me.body().yaw;
                mode.forward = direction(yaw).map(|c| c * 0.1);
                mode.right = direction(yaw + 90.0).map(|c| c * 0.1);

                // Handle stopInWater
                if me.body().in_water && s.stop_in_water.get() {
                    start_fall_flying(s, me);
                    return;
                }

                mode.handle_fall_multiplier(s);
                mode.handle_autopilot(s, me);

                mode.handle_acceleration(s, me);
                mode.handle_horizontal_speed(s, e.movement);
                mode.handle_vertical_speed(s);
            }

            let pos = me.body().pos;
            let chunk_x = ((pos[0] + mode.vel[0]) / 16.0) as i32;
            let chunk_z = ((pos[2] + mode.vel[2]) / 16.0) as i32;
            if s.dont_go_into_unloaded_chunks.get() && !me.has_chunk(chunk_x, chunk_z) {
                mode.acceleration = 0.0;
                e.set(me, [0.0, mode.vel[1], 0.0]);
            } else if !bounce {
                e.set(me, mode.vel);
            }

            if mode.is(ElytraFlightModes::Packet) {
                // currentMode.onPlayerMove()
                me.set(Put::Flying(true));
                me.set(Put::FlySpeed(s.horizontal_speed.get() as f32 / 20.0));
            }
        } else if mode.last_forward_pressed && !bounce {
            keys::set_down(keys::UP, false);
            mode.last_forward_pressed = false;
        }

        if s.no_crash.get() && me.body().fall_flying && !bounce {
            let p = me.body();
            let length = p.velocity.iter().map(|c| c * c).sum::<f64>().sqrt();
            let scale = if length < f64::from(1.0E-5_f32) { 0.0 } else { 1.0 / length };
            let ahead: [f64; 3] = std::array::from_fn(|i| p.pos[i] + p.velocity[i] * scale * f64::from(s.crash_look_ahead.get()));
            let hit = me.clip(p.pos, [ahead[0], p.pos[1], ahead[2]], ClipBlock::Collider, ClipFluid::None);
            if hit.is_some_and(|h| !h.miss) {
                e.set(me, [0.0, mode.vel[1], 0.0]);
            }
        }

        if s.auto_hover.get()
            && keys::shift_input()
            && !super::is_on("freecam")
            && me.body().fall_flying
            && !bounce
        {
            let [x, y, z] = me.body().block_pos();
            let collidable = |pos| me.has_collision(pos) || me.fluid(pos).is_some();
            let under = collidable([x, y - 1, z]);
            let under2 = collidable([x, y - 2, z]);
            // clamp between -50 and 20 (>= 30 will pop you off, but lag makes that threshold lower)
            let clamp = || me.set(Put::Pitch(me.body().pitch.clamp(-50.0, 20.0)));
            if !under && under2 {
                e.set_y(me, f64::from(-0.1_f32));
                clamp();
            }
            if under {
                e.set_y(me, f64::from(-0.03_f32));
                clamp();
                if me.body().pos[1] <= f64::from((y - 1) as f32 + 1.34_f32) {
                    e.set_y(me, 0.0);
                    me.set(Put::Shift(false));
                }
            }
        }
    }

    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        self.settle();
        let Some(me) = motion::me() else { return };
        self.mode.on_tick(&self.s, host);
        match self.mode.kind {
            ElytraFlightModes::Vanilla => {}
            ElytraFlightModes::Packet => self.mode.packet_tick(&self.s, me),
            ElytraFlightModes::Pitch40 => self.mode.pitch40_tick(&self.s, me),
            ElytraFlightModes::Bounce => self.mode.bounce_tick(&self.s, me),
        }
    }

    fn tick_pre(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.settle();
        let Some(me) = motion::me() else { return };
        if self.mode.is(ElytraFlightModes::Bounce) && check_conditions(me) && self.s.sprint.get() {
            me.set(Put::Sprinting(true));
        }
    }

    fn packet_sending(&mut self, _: &Module, me: Me, packet: &mut Out) -> bool {
        self.settle();
        match (self.mode.kind, packet) {
            (ElytraFlightModes::Packet, Out::Move(_)) => start_fall_flying(&self.s, me),
            (ElytraFlightModes::Bounce, Out::Command { action: START_FALL_FLYING, .. }) if !self.s.sprint.get() => {
                me.set(Put::Sprinting(true));
            }
            _ => {}
        }
        true
    }

    fn packet_received(&mut self, _: &Module, me: Me, packet: &mut In) -> bool {
        self.settle();
        if let In::Position { .. } = packet {
            self.mode.acceleration = 0.0;
            if self.mode.is(ElytraFlightModes::Bounce) {
                self.mode.rubberbanded = true;
                me.set(Put::FallFlying(false));
            }
        }
        true
    }

    fn info_string(&self) -> Option<String> {
        Some(match self.s.flight_mode.get() {
            ElytraFlightModes::Vanilla => "Vanilla".into(),
            ElytraFlightModes::Packet => "Packet".into(),
            ElytraFlightModes::Pitch40 => "Pitch40".into(),
            ElytraFlightModes::Bounce => "Bounce".into(),
        })
    }
}
