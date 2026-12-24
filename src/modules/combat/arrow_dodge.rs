//! `systems.modules.combat.ArrowDodge`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::modules::render::trajectories;
use crate::player::add;
use crate::settings::{Setting, Settings, boolean, double, int};
use crate::{game, interact, mobs, player, utils};
use mod_api::{ClientHost, EntityRef};

crate::meteor_enum! {
    pub enum MoveType { Velocity => "Velocity", Packet => "Packet" }
}

struct ArrowDodge {
    move_type: Setting<MoveType>,
    move_speed: Setting<f64>,
    distance_check: Setting<f64>,
    ground_check: Setting<bool>,
    all_projectiles: Setting<bool>,
    ignore_own: Setting<bool>,
    simulation_steps: Setting<i32>,
    directions: [[f64; 3]; 8],
    points: Vec<[f64; 3]>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "arrow-dodge", "Tries to dodge arrows coming at you."),
        ArrowDodge::new,
    );
}

fn is_own(me: EntityRef, me_uuid: Option<u128>, projectile: EntityRef) -> bool {
    mobs::spawn(projectile.id()).is_some_and(|s| {
        (s.data_uuid.is_some() && s.data_uuid == me_uuid) || (s.data != 0 && s.data as u32 == me.id())
    })
}

impl ArrowDodge {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let m = settings.group("Movement");
        ArrowDodge {
            move_type: m.add(MoveType::setting(
                "move-type",
                "The way you are moved by this module.",
                MoveType::Velocity,
            )),
            move_speed: m
                .add(double("move-speed", "How fast should you be when dodging arrow.", 1.0).min(0.01).slider(0.01, 5.0)),
            distance_check: m.add(
                double(
                    "distance-check",
                    "How far should an arrow be from the player to be considered not hitting.",
                    1.0,
                )
                .min(0.01)
                .slider(0.01, 5.0),
            ),
            ground_check: g.add(boolean("ground-check", "Tries to prevent you from falling to your death.", true)),
            all_projectiles: g.add(boolean("all-projectiles", "Dodge all projectiles, not only arrows.", false)),
            ignore_own: g.add(boolean("ignore-own", "Ignore your own projectiles.", true)),
            simulation_steps: g.add(
                int("simulation-steps", "How many steps to simulate projectiles. Zero for no limit.", 500)
                    .slider_max(5000),
            ),
            directions: [
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
                [-1.0, 0.0, 1.0],
                [1.0, 0.0, 0.0],
                [-1.0, 0.0, 0.0],
                [1.0, 0.0, -1.0],
                [0.0, 0.0, -1.0],
                [-1.0, 0.0, -1.0],
            ],
            points: Vec::new(),
        }
    }

    fn go(&self, host: &mut dyn ClientHost, v: [f64; 3]) {
        match self.move_type.get() {
            MoveType::Velocity => game::set_velocity(v),
            MoveType::Packet => {
                let at = player::position(host);
                let [x, y, z] = std::array::from_fn(|i| at[i] + v[i]);
                game::send_move(host, Some([x, y, z]), None, Some(false));
                game::send_move(host, Some([x, y - 0.01, z]), None, Some(true));
            }
        }
    }

    fn is_valid(&self, host: &dyn ClientHost, v: [f64; 3], check_ground: bool) -> bool {
        let at = player::position(host);
        let feet: [f64; 3] = std::array::from_fn(|i| at[i] + v[i]);
        let head = [feet[0], feet[1] + 1.0, feet[2]];
        let limit = self.distance_check.get().powi(2);
        let near = |p: &[f64; 3]| {
            utils::squared_distance(*p, feet) < limit || utils::squared_distance(*p, head) < limit
        };
        if self.points.iter().any(near) {
            return false;
        }
        if !check_ground {
            return true;
        }
        let pos = add(player::block_position(host), v.map(|c| c.floor() as i32));
        let open = |pos| {
            let state = host.client_session().client_level().and_then(|l| l.block_state(host, pos));
            state.is_none_or(|s| interact::collision_boxes(host, s).is_empty())
        };
        open(pos) && open(add(pos, [0, 1, 0])) && !(self.ground_check.get() && open(add(pos, [0, -1, 0])))
    }
}

impl Behaviour for ArrowDodge {
    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        self.points.clear();
        let Some(me) = utils::me(host) else { return };
        let uuid = me.known_uuid(host);
        for e in utils::entities(host) {
            let arrow = matches!(utils::kind(host, e).as_ref(), "minecraft:arrow" | "minecraft:spectral_arrow");
            if (!self.all_projectiles.get() && !arrow) || (self.ignore_own.get() && is_own(me, uuid, e)) {
                continue;
            }
            self.points.extend(trajectories::fired_points(host, e, self.simulation_steps.get()));
        }
        if self.is_valid(host, [0.0; 3], false) {
            return;
        }
        let mut speed = self.move_speed.get();
        for _ in 0..500 {
            for i in (1..self.directions.len()).rev() {
                self.directions.swap(i, (utils::random() * (i + 1) as f64) as usize);
            }
            for direction in self.directions {
                let v = direction.map(|c| c * speed);
                if self.is_valid(host, v, true) {
                    self.go(host, v);
                    return;
                }
            }
            speed += self.move_speed.get();
        }
    }
}
