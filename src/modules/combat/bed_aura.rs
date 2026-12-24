//! `systems.modules.combat.BedAura`.
use super::surround::replaceable;
use crate::module::{Behaviour, Category, Info, Module};
use crate::player::{add, center};
use crate::renderer::{Color, Renderer3D, ShapeMode, rgba};
use crate::settings::{Setting, Settings, boolean, color, double, int};
use crate::utils::{self, SortPriority};
use crate::{damage, interact, inv, place, player, rotations};
use mod_api::{ClientHost, EntityRef};

/// `CardinalDirection`.
#[derive(Clone, Copy, PartialEq)]
enum Cardinal {
    North,
    East,
    South,
    West,
}

impl Cardinal {
    const ALL: [Self; 4] = [Self::North, Self::East, Self::South, Self::West];
    fn step(self) -> [i32; 3] {
        match self {
            Self::North => [0, 0, -1],
            Self::East => [1, 0, 0],
            Self::South => [0, 0, 1],
            Self::West => [-1, 0, 0],
        }
    }
}

struct BedAura {
    delay: Setting<i32>,
    strict_direction: Setting<bool>,
    target_range: Setting<f64>,
    priority: Setting<SortPriority>,
    min_damage: Setting<f64>,
    max_self_damage: Setting<f64>,
    anti_suicide: Setting<bool>,
    auto_move: Setting<bool>,
    auto_move_slot: Setting<i32>,
    auto_switch: Setting<bool>,
    pause_on_eat: Setting<bool>,
    pause_on_drink: Setting<bool>,
    pause_on_mine: Setting<bool>,
    swing: Setting<bool>,
    render: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    side: Setting<Color>,
    line: Setting<Color>,
    direction: Cardinal,
    target: Option<EntityRef>,
    name: Option<String>,
    place_pos: Option<[i32; 3]>,
    break_pos: Option<[i32; 3]>,
    timer: i32,
    /// What the queued rotation will place.
    pending: Option<([i32; 3], inv::Found)>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "bed-aura", "Automatically places and explodes beds in the Nether and End."),
        BedAura::new,
    );
}

fn is_bed(host: &dyn ClientHost, stack: Option<&mod_api::ItemStack>) -> bool {
    inv::in_tag(host, stack, "minecraft:beds")
}

fn is_bed_block(host: &dyn ClientHost, pos: [i32; 3]) -> bool {
    player::block_id(host, pos).ends_with("_bed")
}

impl BedAura {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let t = settings.group("Targeting");
        let i = settings.group("Inventory");
        let p = settings.group("Pause");
        let r = settings.group("Render");
        let auto_move = i.add(boolean("auto-move", "Moves beds into a selected hotbar slot.", false));
        let on = auto_move.clone();
        BedAura {
            delay: g.add(int("delay", "The delay between placing beds in ticks.", 9).min(0).slider_max(20)),
            strict_direction: g.add(boolean(
                "strict-direction",
                "Only places beds in the direction you are facing.",
                false,
            )),
            target_range: t
                .add(double("target-range", "The range at which players can be targeted.", 4.0).min(0).slider_max(5)),
            priority: t.add(SortPriority::setting(
                "target-priority",
                "How to filter targets within range.",
                SortPriority::LowestHealth,
            )),
            min_damage: t.add(
                double("min-damage", "The minimum damage to inflict on your target.", 7.0).range(0, 36).slider_max(36),
            ),
            max_self_damage: t.add(
                double("max-self-damage", "The maximum damage to inflict on yourself.", 7.0)
                    .range(0, 36)
                    .slider_max(36),
            ),
            anti_suicide: t.add(boolean("anti-suicide", "Will not place and break beds if they will kill you.", true)),
            auto_move,
            auto_move_slot: i.add(
                int("auto-move-slot", "The slot auto move moves beds to.", 9)
                    .range(1, 9)
                    .slider(1, 9)
                    .visible(move || on.get()),
            ),
            auto_switch: i.add(boolean("auto-switch", "Switches to and from beds automatically.", true)),
            pause_on_eat: p.add(boolean("pause-on-eat", "Pauses while eating.", true)),
            pause_on_drink: p.add(boolean("pause-on-drink", "Pauses while drinking.", true)),
            pause_on_mine: p.add(boolean("pause-on-mine", "Pauses while mining.", true)),
            swing: r.add(boolean("swing", "Whether to swing hand client-side.", true)),
            render: r.add(boolean("render", "Renders the block where it is placing a bed.", true)),
            shape_mode: r.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both)),
            side: r.add(color("side-color", "The side color for positions to be placed.", rgba(15, 255, 211, 75))),
            line: r.add(color("line-color", "The line color for positions to be placed.", rgba(15, 255, 211, 255))),
            direction: Cardinal::North,
            target: None,
            name: None,
            place_pos: None,
            break_pos: None,
            timer: 0,
            pending: None,
        }
    }

    fn survives(&self, host: &dyn ClientHost, damage: f32) -> bool {
        !self.anti_suicide.get() || player::total_health(host) - damage > 0.0
    }

    fn find_place(&mut self, host: &dyn ClientHost, me: EntityRef, target: EntityRef) -> Option<[i32; 3]> {
        if !inv::find(host, &|s| is_bed(host, s)).found() {
            return None;
        }
        let feet = target.position(host)?.map(|c| c.floor() as i32);
        // `Direction.fromYRot`
        let yaw = host.local_rotation()?[0];
        let facing = [Cardinal::South, Cardinal::West, Cardinal::North, Cardinal::East]
            [((f64::from(yaw) / 90.0 + 0.5).floor() as i64 & 3) as usize];
        for up in [1, 0, 2] {
            for dir in Cardinal::ALL {
                let along = dir == facing || dir.step().map(|c| -c) == facing.step();
                if self.strict_direction.get() && !along {
                    continue;
                }
                let head = add(feet, [0, up, 0]);
                let foot = add(head, dir.step());
                let [head_self, foot_self] = [head, foot].map(|p| damage::bed(host, me, p.map(f64::from)));
                let limit = self.max_self_damage.get();
                if replaceable(host, head)
                    && place::can_place(host, foot, true)
                    && f64::from(damage::bed(host, target, head.map(f64::from))) >= self.min_damage.get()
                    && f64::from(foot_self) < limit
                    && f64::from(head_self) < limit
                    && self.survives(host, head_self)
                    && self.survives(host, foot_self)
                {
                    self.direction = dir;
                    return Some(foot);
                }
            }
        }
        None
    }

    fn find_break(&self, host: &dyn ClientHost, me: EntityRef, target: EntityRef) -> Option<[i32; 3]> {
        let feet = target.position(host)?.map(|c| c.floor() as i32);
        let range = self.target_range.get().ceil() as i32;
        for z in -range..=range {
            for y in -range..=range {
                for x in -range..=range {
                    let pos = add(feet, [x, y, z]);
                    if !is_bed_block(host, pos) {
                        continue;
                    }
                    let at = pos.map(f64::from);
                    if !interact::within_reach(host, at) || f64::from(damage::bed(host, target, at)) < self.min_damage.get()
                    {
                        continue;
                    }
                    let own = damage::bed(host, me, at);
                    if f64::from(own) < self.max_self_damage.get() && self.survives(host, own) {
                        return Some(pos);
                    }
                }
            }
        }
        None
    }

    fn place_bed(&mut self, host: &dyn ClientHost) -> bool {
        let Some(pos) = self.place_pos else { return false };
        let bed = inv::find_in_hotbar(host, &|s| is_bed(host, s));
        if bed.hand(host).is_none() && !self.auto_switch.get() {
            return false;
        }
        let yaw = match self.direction {
            Cardinal::East => 90.0,
            Cardinal::South => 180.0,
            Cardinal::West => -90.0,
            Cardinal::North => 0.0,
        };
        let (_, pitch) = interact::angles_to(host, pos).unwrap_or_default();
        self.pending = Some((pos, bed));
        rotations::rotate_with(yaw, pitch, 0, false, Some(rotations::call("bed-aura", 0)));
        true
    }
}

impl Behaviour for BedAura {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.timer = self.delay.get();
        self.direction = Cardinal::North;
    }

    fn tick_post(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let dimension = host.client_session().client_level().and_then(|l| l.dimension().id(host));
        if dimension.is_some_and(|d| d.to_string() == "minecraft:overworld") {
            m.error(host, "You can't blow up beds in this dimension, disabling.");
            m.queue_toggle();
            return;
        }
        if player::should_pause(host, self.pause_on_mine.get(), self.pause_on_eat.get(), self.pause_on_drink.get()) {
            return;
        }
        self.target = player::player_target(host, self.target_range.get(), self.priority.get());
        self.name = self.target.map(|t| utils::entity_name(host, t));
        let (Some(target), Some(me)) = (self.target, utils::me(host)) else {
            self.place_pos = None;
            self.break_pos = None;
            return;
        };
        if self.auto_move.get() {
            let bed = inv::find(host, &|s| is_bed(host, s));
            let slot = self.auto_move_slot.get() - 1;
            if bed.found() && bed.slot != slot {
                inv::move_(host, bed.slot, slot);
            }
        }
        if self.break_pos.is_none() {
            self.place_pos = self.find_place(host, me, target);
        }
        if self.timer <= 0 && self.place_bed(host) {
            self.timer = self.delay.get();
        } else {
            self.timer -= 1;
        }
        if self.break_pos.is_none() {
            self.break_pos = self.find_break(host, me, target);
        }
        if let Some(pos) = self.break_pos.take().filter(|&p| is_bed_block(host, p)) {
            place::interact(pos, [0, 1, 0], center(pos), true, false);
        }
    }

    fn rotated(&mut self, _m: &Module, host: &mut dyn ClientHost, _tag: i32) {
        if let Some((pos, bed)) = self.pending.take() {
            place::place_at(host, pos, bed, None, self.swing.get(), true, true);
            self.break_pos = Some(pos);
        }
    }

    fn render_3d(&mut self, _m: &Module, _host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let (true, Some(pos), None) = (self.render.get(), self.place_pos, self.break_pos) else { return };
        let [x, y, z] = pos.map(f64::from);
        let (from, to) = match self.direction {
            Cardinal::North => ([x, y, z], [x + 1.0, y + 0.6, z + 2.0]),
            Cardinal::South => ([x, y, z - 1.0], [x + 1.0, y + 0.6, z + 1.0]),
            Cardinal::East => ([x - 1.0, y, z], [x + 1.0, y + 0.6, z + 1.0]),
            Cardinal::West => ([x, y, z], [x + 2.0, y + 0.6, z + 1.0]),
        };
        let mut r = Renderer3D::default();
        r.boxed(from, to, self.side.get(), self.line.get(), self.shape_mode.get(), 0);
        r.flush(&mut *event.draw);
    }

    fn info_string(&self) -> Option<String> {
        self.name.clone()
    }
}
