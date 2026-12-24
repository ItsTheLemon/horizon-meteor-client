//! `systems.modules.movement.NoFall`.
use crate::pathing::{self, Assume};
use super::is_on;
use crate::inv::{self, Found};
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{self, In, Me, Move, Out, Set as Put};
use crate::settings::{Setting, Settings, boolean};
use crate::{game, interact, place, player, rotations, utils};
use mod_api::{BlockFace, ClientHost, ClipBlock, ClipFluid, ClipHit, LevelRef};
use std::cell::Cell;
use std::rc::Rc;

crate::meteor_enum!(
    pub enum Mode { Packet => "Packet", NoGround => "NoGround", AirPlace => "AirPlace", Place => "Place" }
);
crate::meteor_enum!(
    pub enum PlacedItem { Bucket => "Bucket", PowderSnow => "PowderSnow", HayBale => "HayBale", Cobweb => "Cobweb", SlimeBlock => "SlimeBlock" }
);
crate::meteor_enum!(
    pub enum PlaceMode { BeforeDamage => "BeforeDamage", BeforeDeath => "BeforeDeath" }
);

#[derive(Clone)]
struct Set {
    mode: Setting<Mode>,
    reset_on_disable: Setting<bool>,
    placed_item: Setting<PlacedItem>,
    air_place_mode: Setting<PlaceMode>,
    rotate: Setting<bool>,
    anchor: Setting<bool>,
    anti_bounce: Setting<bool>,
    pause_on_mace: Setting<bool>,
}

impl Set {
    fn new(settings: &Settings, changed: Rc<Cell<bool>>) -> Self {
        let sg_general = settings.default_group();
        let mode = sg_general.add(Mode::setting("mode", "The way you are saved from fall damage.", Mode::Packet).on_changed(move |_| changed.set(true)));
        let reset_on_disable = sg_general.add(boolean("reset-on-disable", "Sends reset packets when disabling No Ground.", true).visible({ let mode = mode.clone(); move || mode.get() == Mode::NoGround }));
        let placed_item = sg_general.add(PlacedItem::setting("placed-item", "Which block to place.", PlacedItem::Bucket).visible({ let mode = mode.clone(); move || mode.get() == Mode::Place }));
        let air_place_mode = sg_general.add(PlaceMode::setting("air-place-mode", "Whether place mode places before you die or before you take damage.", PlaceMode::BeforeDeath).visible({ let mode = mode.clone(); move || mode.get() == Mode::AirPlace }));
        let rotate = sg_general.add(boolean("rotate", "Rotates toward placement and bucket pickup targets.", true).visible({ let mode = mode.clone(); move || mode.get() == Mode::Place || mode.get() == Mode::AirPlace }));
        let anchor = sg_general.add(boolean("anchor", "Centers the player and reduces movement when using bucket or air place mode.", true).visible({ let mode = mode.clone(); move || mode.get() == Mode::Place || mode.get() == Mode::AirPlace }));
        let anti_bounce = sg_general.add(boolean("anti-bounce", "Disables bouncing on slime-block and bed upon landing.", true));
        let pause_on_mace = sg_general.add(boolean("pause-on-mace", "Pauses NoFall when using a mace.", true).visible({ let mode = mode.clone(); move || mode.get() != Mode::NoGround }));
        Set { mode, reset_on_disable, placed_item, air_place_mode, rotate, anchor, anti_bounce, pause_on_mace }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "no-fall", "Attempts to prevent you from taking fall damage."), NoFall::new);
}

// ---- behaviour
super::shared!("no-fall");

impl PlacedItem {
    fn item(self) -> &'static str {
        match self {
            PlacedItem::Bucket => "minecraft:water_bucket",
            PlacedItem::PowderSnow => "minecraft:powder_snow_bucket",
            PlacedItem::HayBale => "minecraft:hay_block",
            PlacedItem::Cobweb => "minecraft:cobweb",
            PlacedItem::SlimeBlock => "minecraft:slime_block",
        }
    }
}

impl PlaceMode {
    fn test(self, host: &dyn ClientHost, fall_height: f32) -> bool {
        match self {
            PlaceMode::BeforeDamage => fall_height > 2.0,
            PlaceMode::BeforeDeath => fall_height > player::total_health(host).max(2.0),
        }
    }
}

/// `queueBucketUse`'s `use`.
#[derive(Clone)]
struct Use {
    tag: i32,
    item: Found,
    hit: ClipHit,
    placed: PlacedItem,
    pickup: bool,
    level: Option<LevelRef>,
    movement_yaw: f32,
}

thread_local! {
    /// The sequence of the use packet a bucket use sent; set while one runs. This module does not hear its
    /// own packets.
    static USED: Cell<Option<i32>> = const { Cell::new(None) };
}

/// Every packet on its way out, for [`USED`].
pub fn note_use(packet: &Out) {
    if let (Some(_), Out::UseItem { sequence, .. } | Out::UseItemOn { sequence, .. }) = (USED.get(), packet) {
        USED.set(Some(*sequence));
    }
}

/// `cancelBounce()`.
pub fn cancel_bounce() -> bool {
    on().is_some_and(|s| s.anti_bounce.get())
}

struct NoFall {
    s: Set,
    pre_path_manager_no_fall: bool,
    /// The mode was changed: `clearPlacement()` is due.
    changed: Rc<Cell<bool>>,
    target_pos: Option<[i32; 3]>,
    recovery_item: Option<PlacedItem>,
    timer: i32,
    settled_ticks: i32,
    placement_sequence: i32,
    pickup_sequence: i32,
    acknowledged_sequence: i32,
    pending_bucket_use: Option<Use>,
    /// The use a queued rotation runs, by its tag.
    turned: Option<Use>,
    placement_world: Option<LevelRef>,
}

fn level(host: &dyn ClientHost) -> Option<LevelRef> {
    host.client_session().client_level()
}

fn holds(me: Me, offhand: bool, id: &str) -> bool {
    let host = me.host();
    let stack = if offhand { inv::off_hand(host) } else { inv::main_hand(host) };
    inv::is(host, stack.as_ref(), id)
}

fn recovery_timeout(ping: i32) -> i32 {
    20 + (f64::from(ping.max(0)) / 50.0).ceil() as i32
}

/// Reach does not extend the server's interaction range.
fn is_within_place_reach(me: Me, at: [f64; 3]) -> bool {
    let range = me.attribute("minecraft:block_interaction_range");
    utils::squared_distance(me.body().eye(), at) <= range * range
}

fn water_source(me: Me, pos: [i32; 3]) -> bool {
    me.fluid(pos).is_some_and(|f| f.water && f.source)
}

fn placed_there(me: Me, item: Option<PlacedItem>, pos: [i32; 3]) -> bool {
    if item == Some(PlacedItem::Bucket) { water_source(me, pos) } else { me.block(pos) == "minecraft:powder_snow" }
}

fn above([x, y, z]: [i32; 3]) -> [i32; 3] {
    [x, y + 1, z]
}

fn find_landing_surface(me: Me, movement_yaw: f32) -> Option<ClipHit> {
    let p = me.body();
    let (mut pos, mut velocity) = (p.pos, p.velocity);
    let mut gravity = me.attribute("minecraft:gravity");
    if p.slow_falling {
        gravity = gravity.min(0.01);
    }
    let drag = me.attribute("minecraft:air_drag_modifier");
    let horizontal_drag = (1.0 - 0.09 * drag).clamp(0.0, 1.0);
    let vertical_drag = (1.0 - 0.02 * drag).clamp(0.0, 1.0);
    let (mut x, mut z) = (f64::from(p.xxa), f64::from(p.zza));
    let length = x * x + z * z;
    if length > 1.0 {
        (x, z) = (x / length.sqrt(), z / length.sqrt());
    }
    let speed = if p.sprinting { 0.026 } else { 0.02 };
    (x, z) = (x * speed, z * speed);
    let (sin, cos) = f64::from(movement_yaw).to_radians().sin_cos();
    let acceleration = [x * cos - z * sin, 0.0, z * cos + x * sin];

    // Simulate only the nearby landing window, without changing the player's movement.
    for _ in 0..8 {
        for i in 0..3 {
            velocity[i] += acceleration[i];
        }
        let movement = me.collide(pos, velocity);
        let next: [f64; 3] = std::array::from_fn(|i| pos[i] + movement[i]);
        if let Some(path) = me.clip(pos, next, ClipBlock::Collider, ClipFluid::Water) {
            if me.fluid(path.block).is_some_and(|f| f.water) {
                return None;
            }
        }
        if movement[1] > velocity[1] + 1e-7 {
            // The bounding box can land on a ledge before its center reaches it.
            let radius = p.width / 2.0 - 0.001;
            for corner in 0..5 {
                let x = if corner == 0 { 0.0 } else if corner & 1 == 0 { radius } else { -radius };
                let z = if corner == 0 { 0.0 } else if corner <= 2 { radius } else { -radius };
                let feet = [next[0] + x, next[1], next[2] + z];
                let (from, to) = ([feet[0], feet[1] + 0.01, feet[2]], [feet[0], feet[1] - 0.01, feet[2]]);
                let hit = me.clip(from, to, ClipBlock::Outline, ClipFluid::None);
                if let Some(hit) = hit.filter(|h| h.face == BlockFace::Up) {
                    return Some(hit);
                }
            }
            return None;
        }
        pos = next;
        velocity = [
            if movement[0] == velocity[0] { velocity[0] * horizontal_drag } else { 0.0 },
            (velocity[1] - gravity) * vertical_drag,
            if movement[2] == velocity[2] { velocity[2] * horizontal_drag } else { 0.0 },
        ];
    }
    None
}

/// AirPlace's `place`.
fn air_place(host: &mut dyn ClientHost) {
    let Some(me) = motion::me() else { return };
    let before = me.body().velocity[1];
    me.set_velocity_y(0.0);
    let [x, y, z] = me.body().block_pos();
    let item = inv::find_in_hotbar(host, &|s| s.is_some_and(|s| host.item_block(s.item()).is_some()));
    place::place_at(host, [x, y - 1, z], item, None, true, true, true);
    me.set_velocity_y(before);
}

impl NoFall {
    fn new(settings: &Settings) -> Self {
        let changed = Rc::new(Cell::new(false));
        let s = Set::new(settings, changed.clone());
        share(&s);
        NoFall {
            s,
            changed,
            pre_path_manager_no_fall: false,
            target_pos: None,
            recovery_item: None,
            timer: 0,
            settled_ticks: 0,
            placement_sequence: -1,
            pickup_sequence: -1,
            acknowledged_sequence: -1,
            pending_bucket_use: None,
            turned: None,
            placement_world: None,
        }
    }
    fn update_path_manager(&self) {
        let mode = self.s.mode.get();
        pathing::settings::set(Assume::NoFall, mode == Mode::Packet || mode == Mode::NoGround || self.pre_path_manager_no_fall);
    }
    fn clear_placement(&mut self) {
        self.target_pos = None;
        self.recovery_item = None;
        self.timer = 0;
        self.settled_ticks = 0;
        self.placement_sequence = -1;
        self.pickup_sequence = -1;
        self.pending_bucket_use = None;
    }
    /// The setting's `onChanged`, which cannot reach the module itself.
    fn settle(&mut self) {
        if self.changed.replace(false) {
            self.update_path_manager();
            self.clear_placement();
        }
    }
    fn maced(&self, me: Me) -> bool {
        self.s.pause_on_mace.get() && holds(me, false, "minecraft:mace")
    }
    fn place_tick(&mut self, host: &mut dyn ClientHost, me: Me) {
        if self.s.mode.get() != Mode::Place {
            return;
        }
        if self.placement_world != level(host) {
            self.clear_placement();
            self.acknowledged_sequence = -1;
            self.placement_world = level(host);
        }
        let p = me.body();
        if p.instabuild || p.spectator || self.maced(me) {
            return;
        }
        if let Some(target) = self.target_pos {
            self.timer += 1;
            let settled = p.fall_distance == 0.0
                && (p.on_ground
                    || self.recovery_item == Some(PlacedItem::PowderSnow) && p.in_powder_snow && p.velocity[1] >= -0.1);
            // A completed landing remains safe while waiting for the server acknowledgment.
            if self.settled_ticks < 2 {
                self.settled_ticks = if settled { self.settled_ticks + 1 } else { 0 };
            }
            // Keep the target through pickup prediction so rejected pickups can retry.
            if self.pickup_sequence >= 0 && self.acknowledged_sequence < self.pickup_sequence {
                if self.timer > recovery_timeout(me.ping()) {
                    self.clear_placement();
                }
                return;
            }
            self.pickup_sequence = -1;

            // canCollect
            let placed = self.placement_sequence >= 0 && self.acknowledged_sequence >= self.placement_sequence;
            if placed && self.settled_ticks >= 2 {
                if !placed_there(me, self.recovery_item, target) {
                    self.clear_placement();
                } else if let Some(item) = self.recovery_item {
                    let hit = ClipHit {
                        miss: false,
                        block: target,
                        face: BlockFace::Up,
                        location: player::center(target),
                        inside: false,
                        world_border: false,
                    };
                    let bucket = inv::find_item_in_hotbar(host, &["minecraft:bucket"]);
                    self.queue_bucket_use(host, me, bucket, hit, item, true);
                }
            }

            // A rejected prediction must not prevent the next clutch.
            if self.target_pos.is_some()
                && self.pickup_sequence < 0
                && self.placement_sequence >= 0
                && self.acknowledged_sequence >= self.placement_sequence
                && !placed_there(me, self.recovery_item, target)
            {
                self.clear_placement();
            }
            if self.timer > recovery_timeout(me.ping()) {
                self.clear_placement();
            }
            if self.target_pos.is_some() {
                return;
            }
        }

        // A rejected water prediction may have reset the client's fall distance.
        let p = me.body();
        let speed_y = p.velocity[1];
        if speed_y >= 0.0 || (p.fall_distance <= 3.0 && speed_y > -0.6) || p.in_water {
            return;
        }
        let mut item = self.s.placed_item.get();
        if item == PlacedItem::Bucket && me.water_evaporates() {
            item = PlacedItem::PowderSnow;
        }
        let found = inv::find_item_in_hotbar(host, &[item.item()]);
        if !found.found() {
            return;
        }
        if self.s.anchor.get() {
            player::center_player(host);
        }
        let Some(hit) = find_landing_surface(me, p.yaw) else { return };
        if item == PlacedItem::Bucket || item == PlacedItem::PowderSnow {
            self.queue_bucket_use(host, me, found, hit, item, false);
        } else if is_within_place_reach(me, hit.location) {
            place::place_at(host, above(hit.block), found, self.s.rotate.get().then_some(10), true, true, true);
        }
    }
    fn queue_bucket_use(&mut self, host: &mut dyn ClientHost, me: Me, item: Found, hit: ClipHit, placed: PlacedItem, pickup: bool) {
        if !item.found() {
            return;
        }
        // Use reachable water before falling again, rather than waiting until after movement.
        let use_now = pickup || is_within_place_reach(me, hit.location);
        let aim = if pickup { player::center(hit.block) } else { hit.location };
        let tag = self.turned.as_ref().map_or(0, |u| u.tag.wrapping_add(1));
        let r#use = Use { tag, item, hit, placed, pickup, level: level(host), movement_yaw: me.body().yaw };
        if self.s.rotate.get() {
            let (yaw, pitch) = player::angles(host, aim);
            let callback = (!use_now).then(|| rotations::call("no-fall", tag));
            rotations::rotate_with(yaw, pitch, i32::MAX, true, callback);
            self.turned = Some(r#use.clone());
        } else if !use_now {
            self.pending_bucket_use = Some(r#use.clone());
        }
        if use_now {
            self.run_use(host, r#use);
        }
    }
    fn run_use(&mut self, host: &mut dyn ClientHost, u: Use) {
        let Some(me) = motion::me() else { return };
        if !is_on("no-fall") || level(host) != u.level || self.s.mode.get() != Mode::Place || self.maced(me) {
            return;
        }
        if u.pickup && (self.target_pos != Some(u.hit.block) || self.pickup_sequence >= 0) {
            return;
        }
        let landing = if u.pickup { Some(u.hit) } else { find_landing_surface(me, u.movement_yaw) };
        let Some(landing) = landing else { return };
        let mut aim = if u.pickup { player::center(u.hit.block) } else { landing.location };
        let mut current = landing.clone();
        if !u.pickup {
            // Recheck placement after movement; pickup uses the normal bucket interaction.
            let eyes = me.body().eye();
            let far = utils::squared_distance(eyes, aim).sqrt();
            let scale = if far < f64::from(1.0E-5_f32) { 0.0 } else { 0.01 / far };
            let end = std::array::from_fn(|i| aim[i] + (aim[i] - eyes[i]) * scale);
            let Some(hit) = me.clip(eyes, end, ClipBlock::Outline, ClipFluid::None) else { return };
            if hit.block != landing.block
                || !is_within_place_reach(me, hit.location)
                || hit.face != BlockFace::Up
                || me.body().on_ground
            {
                return;
            }
            aim = hit.location;
            current = hit;
        }
        if !self.use_bucket(host, me, u.item, &current, u.placed, u.pickup, aim) {
            return;
        }
        if !u.pickup {
            let on_it = u.placed == PlacedItem::Bucket && water_source(me, current.block);
            self.target_pos = Some(if on_it { current.block } else { above(current.block) });
            self.recovery_item = Some(u.placed);
            self.timer = 0;
            self.settled_ticks = 0;
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn use_bucket(&mut self, host: &mut dyn ClientHost, me: Me, item: Found, hit: &ClipHit, placed: PlacedItem, pickup: bool, aim: [f64; 3]) -> bool {
        let p = me.body();
        let slot = inv::selected(host);
        let offhand = item.is_offhand();
        // the hand's item is asked before the slot is chosen, which the server would hear of at once
        let stack = if offhand { inv::off_hand(host) } else { inv::stack(host, item.slot) };
        if !inv::is(host, stack.as_ref(), if pickup { "minecraft:bucket" } else { placed.item() }) {
            return false;
        }
        // Bucket use packets carry their own aim without a movement rotation.
        let (yaw, pitch) = player::angles(host, aim);
        me.set(Put::Yaw(yaw as f32));
        me.set(Put::Pitch(pitch as f32));
        if !offhand {
            interact::select_slot(item.slot as u8);
        }
        if pickup {
            self.pickup_sequence = -1;
        } else {
            self.placement_sequence = -1;
        }
        USED.set(Some(-1));
        let used = if !pickup && placed == PlacedItem::PowderSnow {
            interact::use_item_on(hit.block, motion::normal(hit.face), hit.location, offhand)
        } else {
            game::use_item(offhand)
        };
        if let Some(sequence) = USED.replace(None).filter(|s| *s >= 0) {
            if pickup {
                self.pickup_sequence = sequence;
            } else {
                self.placement_sequence = sequence;
            }
        }
        if !offhand {
            interact::select_slot(slot as u8);
        }
        me.set(Put::Yaw(p.yaw));
        me.set(Put::Pitch(p.pitch));
        used
    }
}

impl Behaviour for NoFall {
    fn on_activate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        self.changed.set(false);
        self.pre_path_manager_no_fall = pathing::settings::get(Assume::NoFall);
        self.update_path_manager();
        self.clear_placement();
        self.placement_world = level(host);
        self.acknowledged_sequence = -1;
    }
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        pathing::settings::set(Assume::NoFall, self.pre_path_manager_no_fall);
        self.clear_placement();
        if self.s.mode.get() != Mode::NoGround || !self.s.reset_on_disable.get() {
            return;
        }
        let Some(me) = motion::me() else { return };
        for height in [0.0000008, 0.0] {
            let [x, y, z] = me.body().pos;
            me.send_move(Some([x, y + height, z]), None, false, false);
        }
    }
    fn game_left(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.clear_placement();
        self.placement_world = None;
        self.acknowledged_sequence = -1;
    }
    fn packet_received(&mut self, _: &Module, _: Me, packet: &mut In) -> bool {
        if let In::BlockAck { sequence } = packet {
            self.acknowledged_sequence = *sequence;
        }
        true
    }
    fn packet_sending(&mut self, _: &Module, me: Me, packet: &mut Out) -> bool {
        let Out::Move(Move { on_ground, .. }) = packet else { return true };
        let p = me.body();
        if p.instabuild || motion::is_tagged() {
            return true;
        }
        if self.s.mode.get() == Mode::NoGround {
            *on_ground = false;
            return true;
        }
        if self.s.mode.get() != Mode::Packet || self.maced(me) {
            return true;
        }
        if is_on("flight") || !p.fall_flying && p.velocity[1] <= -0.5 {
            *on_ground = true;
        }
        true
    }
    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        self.settle();
        let Some(me) = motion::me() else { return };
        // onTick: Airplace mode
        let p = me.body();
        if !p.instabuild
            && !self.maced(me)
            && self.s.mode.get() == Mode::AirPlace
            // Test if fall damage setting is valid
            && self.s.air_place_mode.get().test(host, p.fall_distance as f32)
        {
            // Center and place block
            if self.s.anchor.get() {
                player::center_player(host);
            }
            if self.s.rotate.get() {
                rotations::rotate_then(f64::from(p.yaw), 90.0, i32::MAX, air_place);
            } else {
                air_place(host);
            }
        }
        // onPlaceTick
        self.place_tick(host, me);
    }
    fn send_movement_post(&mut self, _: &Module, me: Me) {
        self.settle();
        if let Some(u) = self.pending_bucket_use.take() {
            self.run_use(me.host(), u);
        }
    }
    fn rotated(&mut self, _: &Module, host: &mut dyn ClientHost, tag: i32) {
        if let Some(u) = self.turned.clone().filter(|u| u.tag == tag) {
            self.run_use(host, u);
        }
    }
    fn info_string(&self) -> Option<String> {
        Some(match self.s.mode.get() {
            Mode::Packet => "Packet".into(),
            Mode::NoGround => "NoGround".into(),
            Mode::AirPlace => "AirPlace".into(),
            Mode::Place => "Place".into(),
        })
    }
}
