//! `systems.modules.combat.BowAimbot`.
use crate::pathing;
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, double, list};
use crate::utils::{self, SortPriority};
use crate::{game, interact, inv, player, rotations};
use mod_api::{ClientHost, EntityRef, GameMode};

/// The ageable entities that are no `Animal`s.
const NOT_ANIMALS: [&str; 5] = [
    "minecraft:villager",
    "minecraft:wandering_trader",
    "minecraft:squid",
    "minecraft:glow_squid",
    "minecraft:dolphin",
];

struct BowAimbot {
    range: Setting<f64>,
    entities: Setting<Vec<String>>,
    priority: Setting<SortPriority>,
    babies: Setting<bool>,
    nametagged: Setting<bool>,
    pause_on_combat: Setting<bool>,
    was_pathing: bool,
    target: Option<EntityRef>,
    name: Option<String>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "bow-aimbot", "Automatically aims your bow for you."),
        |settings: &Settings| {
            let g = settings.default_group();
            BowAimbot {
                range: g.add(
                    double("range", "The maximum range the entity can be to aim at it.", 20.0)
                        .range(0, 100)
                        .slider_max(100),
                ),
                entities: g.add(
                    list(ListOf::EntityType, "entities", "Entities to attack.", &[])
                        .filter(|_, id| utils::is_attackable(id)),
                ),
                priority: g.add(SortPriority::setting(
                    "priority",
                    "What type of entities to target.",
                    SortPriority::LowestHealth,
                )),
                babies: g.add(boolean(
                    "babies",
                    "Whether or not to attack baby variants of the entity.",
                    true,
                )),
                nametagged: g.add(boolean(
                    "nametagged",
                    "Whether or not to attack mobs with a name tag.",
                    false,
                )),
                pause_on_combat: g.add(boolean(
                    "pause-on-combat",
                    "Freezes Baritone temporarily until you released the bow.",
                    false,
                )),
                was_pathing: false,
                target: None,
                name: None,
            }
        },
    );
}

fn item_in_hand(host: &dyn ClientHost) -> bool {
    let held = inv::main_hand(host);
    ["minecraft:bow", "minecraft:crossbow"].iter().any(|i| inv::is(host, held.as_ref(), i))
}

impl BowAimbot {
    fn wants(&self, host: &dyn ClientHost, me: EntityRef, e: EntityRef) -> bool {
        if e == me || host.camera_entity() == Some(e) || player::is_dead(host, e) || e.is_alive(host) == Some(false) {
            return false;
        }
        let kind = utils::kind(host, e);
        player::within(host, e, self.range.get())
            && self.entities.with(|l| l.contains(&kind))
            && (self.nametagged.get() || !matches!(e.custom_name(host), Ok(Some(_))))
            && player::can_see(host, e)
            && (kind != "minecraft:player"
                || (utils::game_mode(host, e) != Some(GameMode::Creative) && !utils::is_friend(host, e)))
            && (self.babies.get() || NOT_ANIMALS.contains(&kind.as_str()) || !is_baby_animal(host, e, &kind))
    }

    fn aim(&self, host: &dyn ClientHost, target: EntityRef) {
        let (Some(at), Some([min, max])) = (target.position(host), target.bounding_box(host)) else { return };
        let velocity = game::bow_power();
        let (me, eye) = (player::position(host), player::eye(host));
        let x = at[0] - me[0];
        let y = at[1] + (max[1] - min[1]) / 2.0 - eye[1];
        let z = at[2] - me[2];
        let distance = (x * x + z * z).sqrt();
        let g = f64::from(0.006_f32);
        let squared = velocity * velocity;
        let v = f64::from(squared);
        let root = (f64::from(squared * squared) - g * (g * (distance * distance) + 2.0 * y * v)).sqrt();
        let pitch = -((v - root) / (g * distance)).atan().to_degrees() as f32;
        let (yaw, straight) = interact::angles_to_entity(host, target).unwrap_or_default();
        rotations::rotate(yaw, if pitch.is_nan() { straight } else { f64::from(pitch) }, 0);
    }
}

fn is_baby_animal(host: &dyn ClientHost, e: EntityRef, kind: &str) -> bool {
    super::kill_aura::is_ageable(kind) && utils::is_baby(host, e)
}

impl Behaviour for BowAimbot {
    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.target = None;
        self.was_pathing = false;
        self.name = None;
    }

    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        let Some(me) = utils::me(host).filter(|&me| !player::is_dead(host, me)) else { return };
        if !item_in_hand(host) || !super::has_arrows(host) {
            return;
        }
        self.target = utils::target(host, &|e| self.wants(host, me, e), self.priority.get());
        self.name = self.target.map(|t| utils::entity_name(host, t));
        let Some(target) = self.target else {
            if self.was_pathing {
                pathing::resume();
                self.was_pathing = false;
            }
            return;
        };
        if game::use_key() {
            if self.pause_on_combat.get() && !self.was_pathing && pathing::is_pathing(host) {
                pathing::pause();
                self.was_pathing = true;
            }
            self.aim(host, target);
        }
    }

    fn info_string(&self) -> Option<String> {
        self.name.clone()
    }
}
