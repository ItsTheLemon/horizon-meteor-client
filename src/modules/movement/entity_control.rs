//! `systems.modules.movement.EntityControl`.
use crate::keys;
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{self, In, Me, Out, horizontal_velocity};
use crate::settings::{ListOf, Setting, Settings, boolean, double, int, list};
use mod_api::ClientHost;

/// `EntityUtils.isRideable` without the minecart and the llamas, in the registry's order.
#[rustfmt::skip]
const RIDEABLE: &[&str] = &[
    "minecraft:acacia_boat", "minecraft:acacia_chest_boat", "minecraft:bamboo_chest_raft", "minecraft:bamboo_raft",
    "minecraft:birch_boat", "minecraft:birch_chest_boat", "minecraft:camel", "minecraft:camel_husk",
    "minecraft:cherry_boat", "minecraft:cherry_chest_boat", "minecraft:dark_oak_boat", "minecraft:dark_oak_chest_boat",
    "minecraft:donkey", "minecraft:happy_ghast", "minecraft:horse", "minecraft:jungle_boat",
    "minecraft:jungle_chest_boat", "minecraft:mangrove_boat", "minecraft:mangrove_chest_boat", "minecraft:mule",
    "minecraft:nautilus", "minecraft:oak_boat", "minecraft:oak_chest_boat", "minecraft:pale_oak_boat",
    "minecraft:pale_oak_chest_boat", "minecraft:pig", "minecraft:skeleton_horse", "minecraft:spruce_boat",
    "minecraft:spruce_chest_boat", "minecraft:strider", "minecraft:zombie_horse", "minecraft:zombie_nautilus",
];

#[derive(Clone)]
struct Set {
    entities: Setting<Vec<String>>,
    spoof_saddle: Setting<bool>,
    max_jump: Setting<bool>,
    lock_yaw: Setting<bool>,
    cancel_server_packets: Setting<bool>,
    speed: Setting<bool>,
    horizontal_speed: Setting<f64>,
    only_on_ground: Setting<bool>,
    in_water: Setting<bool>,
    flight: Setting<bool>,
    vertical_speed: Setting<f64>,
    fall_speed: Setting<f64>,
    anti_kick: Setting<bool>,
    delay: Setting<i32>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_control = settings.group("Control");
        let sg_speed = settings.group("Speed");
        let sg_flight = settings.group("Flight");
        let entities = sg_control.add(list(ListOf::EntityType, "entities", "Target entities.", RIDEABLE).filter(|_, id| RIDEABLE.contains(&id)));
        let spoof_saddle = sg_control.add(boolean("spoof-saddle*", "Lets you control rideable entities without them being saddled. Only works on older server versions.", false));
        let max_jump = sg_control.add(boolean("max-jump", "Sets jump power to maximum.", true));
        let lock_yaw = sg_control.add(boolean("lock-yaw", "Locks the Entity's yaw.", true));
        let cancel_server_packets = sg_control.add(boolean("cancel-server-packets", "Cancels incoming vehicle move packets. WILL desync you from the server if you make an invalid movement.", false));
        let speed = sg_speed.add(boolean("speed", "Makes you go faster horizontally when riding entities.", false));
        let horizontal_speed = sg_speed.add(double("horizontal-speed", "Horizontal speed in blocks per second.", 10.0).min(0).slider_max(50).visible({ let speed = speed.clone(); move || speed.get() }));
        let only_on_ground = sg_speed.add(boolean("only-on-ground", "Use speed only when standing on a block.", false).visible({ let speed = speed.clone(); move || speed.get() }));
        let in_water = sg_speed.add(boolean("in-water", "Use speed when in water.", true).visible({ let speed = speed.clone(); move || speed.get() }));
        let flight = sg_flight.add(boolean("fly", "Allows you to fly with entities.", false));
        let vertical_speed = sg_flight.add(double("vertical-speed", "Vertical speed in blocks per second.", 6.0).min(0).slider_max(20).visible({ let flight = flight.clone(); move || flight.get() }));
        let fall_speed = sg_flight.add(double("fall-speed", "How fast you will fall in blocks per second. Set to a small value to prevent fly kicks.", 0.0).min(0).visible({ let flight = flight.clone(); move || flight.get() }));
        let anti_kick = sg_flight.add(boolean("anti-fly-kick", "Whether to prevent the server from kicking you for flying.", true).visible({ let flight = flight.clone(); move || flight.get() }));
        let delay = sg_flight.add(int("delay", "The amount of delay, in ticks, between flying down a bit and return to original position", 40).min(1).slider_max(80).visible({ let flight = flight.clone(); let anti_kick = anti_kick.clone(); move || flight.get() && anti_kick.get() }));
        Set { entities, spoof_saddle, max_jump, lock_yaw, cancel_server_packets, speed, horizontal_speed, only_on_ground, in_water, flight, vertical_speed, fall_speed, anti_kick, delay }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "entity-control", "Lets you control rideable entities without a saddle.").aliases(&["entity-speed", "entity-fly", "boat-fly"]), EntityControl::new);
}

// ---- behaviour
super::shared!("entity-control");

impl Set {
    fn targets(&self, kind: &str) -> bool {
        self.entities.get().iter().any(|e| e == kind)
    }
}

pub fn active() -> bool {
    on().is_some()
}
pub fn lock_yaw() -> bool {
    on().is_some_and(|s| s.lock_yaw.get())
}
/// `spoofSaddle()`.
pub fn spoof_saddle() -> bool {
    on().is_some_and(|s| s.spoof_saddle.get())
}
/// `maxJump()`.
pub fn max_jump() -> bool {
    on().is_some_and(|s| s.max_jump.get())
}
/// `cancelJump()`, for a vehicle that can jump.
pub fn cancel_jump(kind: &str) -> bool {
    on().is_some_and(|s| s.targets(kind) && s.flight.get())
}

/// What `onEntityMove` asks the entity, whose controlling passenger is the player.
#[derive(Clone, Debug)]
pub struct Driven {
    pub id: u32,
    pub kind: String,
    pub on_ground: bool,
    pub in_water: bool,
    pub flying_vehicle: bool,
}

/// `onEntityMove`: the movement instead of `velocity`, when the module takes the entity.
pub fn entity_move(me: Me, entity: &Driven, velocity: [f64; 3]) -> Option<[f64; 3]> {
    let s = on()?;
    if !s.targets(&entity.kind) {
        return None;
    }
    let [mut x, mut y, mut z] = velocity;

    // Horizontal movement
    if s.speed.get()
        && (!s.only_on_ground.get() || entity.on_ground || entity.flying_vehicle)
        && (s.in_water.get() || !entity.in_water)
    {
        [x, z] = horizontal_velocity(me, s.horizontal_speed.get());
    }

    // Vertical movement
    if s.flight.get() {
        y = 0.0;
        if keys::is_pressed(me.host(), keys::JUMP) {
            y += s.vertical_speed.get() / 20.0;
        }
        if keys::is_pressed(me.host(), keys::SPRINT) {
            y -= s.vertical_speed.get() / 20.0;
        } else {
            y -= s.fall_speed.get() / 20.0;
        }
    }
    Some([x, y, z])
}

struct EntityControl {
    s: Set,
    delay_left: i32,
    last_packet_y: f64,
    sent_packet: bool,
}

/// `EntityUtils.isOnAir`.
fn is_on_air(me: Me, [x0, y0, z0, x1, y1, z1]: [f64; 6]) -> bool {
    let from = |c: f64| (c - 0.0625).floor() as i32;
    let to = |c: f64| (c + 0.0625).floor() as i32;
    (from(x0)..=to(x1)).all(|x| {
        (from(y0 - 0.55)..=to(y1)).all(|y| (from(z0)..=to(z1)).all(|z| motion::is_air(&me.block([x, y, z]))))
    })
}

impl EntityControl {
    fn new(settings: &Settings) -> Self {
        let s = Set::new(settings);
        share(&s);
        EntityControl { s, delay_left: 0, last_packet_y: f64::MAX, sent_packet: false }
    }
    fn should_fly_down(&self, current_y: f64) -> bool {
        current_y >= self.last_packet_y || self.last_packet_y - current_y < 0.03130
    }
}

impl Behaviour for EntityControl {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.delay_left = self.s.delay.get();
        self.sent_packet = false;
        self.last_packet_y = f64::MAX;
    }
    fn tick_pre(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let Some(me) = motion::me() else { return };
        if let Some(v) = me.vehicle().filter(|_| self.sent_packet) {
            let [x, _, z] = v.pos;
            me.send(Out::Vehicle { pos: [x, self.last_packet_y, z], rot: [v.yaw, v.pitch], on_ground: v.on_ground });
            self.sent_packet = false;
        }
        self.delay_left -= 1;
    }
    fn packet_sending(&mut self, _: &Module, me: Me, packet: &mut Out) -> bool {
        let Out::Vehicle { pos, .. } = packet else { return true };
        if !self.s.anti_kick.get() {
            return true;
        }
        let current_y = pos[1];
        if self.delay_left <= 0
            && !self.sent_packet
            && self.should_fly_down(current_y)
            && me.vehicle().is_some_and(|v| is_on_air(me, v.bounds) && !v.flying)
        {
            pos[1] = self.last_packet_y - 0.03130;
            self.sent_packet = true;
            self.delay_left = self.s.delay.get();
        }
        self.last_packet_y = current_y;
        true
    }
    fn packet_received(&mut self, _: &Module, _: Me, packet: &mut In) -> bool {
        !(matches!(packet, In::Vehicle { .. }) && self.s.cancel_server_packets.get())
    }
}
