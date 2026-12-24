//! `systems.modules.movement.Velocity`.
use crate::keys;
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{In, Me, me};
use crate::settings::{Setting, Settings, boolean, double};
use mod_api::ClientHost;

#[derive(Clone)]
struct Set {
    knockback: Setting<bool>,
    knockback_horizontal: Setting<f64>,
    knockback_vertical: Setting<f64>,
    explosions: Setting<bool>,
    explosions_horizontal: Setting<f64>,
    explosions_vertical: Setting<f64>,
    liquids: Setting<bool>,
    liquids_horizontal: Setting<f64>,
    liquids_vertical: Setting<f64>,
    entity_push: Setting<bool>,
    entity_push_amount: Setting<f64>,
    blocks: Setting<bool>,
    sinking: Setting<bool>,
    fishing: Setting<bool>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let knockback = sg_general.add(boolean("knockback", "Modifies the amount of knockback you take from attacks.", true));
        let knockback_horizontal = sg_general.add(double("knockback-horizontal", "How much horizontal knockback you will take.", 0.0).slider_max(1).visible({ let knockback = knockback.clone(); move || knockback.get() }));
        let knockback_vertical = sg_general.add(double("knockback-vertical", "How much vertical knockback you will take.", 0.0).slider_max(1).visible({ let knockback = knockback.clone(); move || knockback.get() }));
        let explosions = sg_general.add(boolean("explosions", "Modifies your knockback from explosions.", true));
        let explosions_horizontal = sg_general.add(double("explosions-horizontal", "How much velocity you will take from explosions horizontally.", 0.0).slider_max(1).visible({ let explosions = explosions.clone(); move || explosions.get() }));
        let explosions_vertical = sg_general.add(double("explosions-vertical", "How much velocity you will take from explosions vertically.", 0.0).slider_max(1).visible({ let explosions = explosions.clone(); move || explosions.get() }));
        let liquids = sg_general.add(boolean("liquids", "Modifies the amount you are pushed by flowing liquids.", true));
        let liquids_horizontal = sg_general.add(double("liquids-horizontal", "How much velocity you will take from liquids horizontally.", 0.0).slider_max(1).visible({ let liquids = liquids.clone(); move || liquids.get() }));
        let liquids_vertical = sg_general.add(double("liquids-vertical", "How much velocity you will take from liquids vertically.", 0.0).slider_max(1).visible({ let liquids = liquids.clone(); move || liquids.get() }));
        let entity_push = sg_general.add(boolean("entity-push", "Modifies the amount you are pushed by entities.", true));
        let entity_push_amount = sg_general.add(double("entity-push-amount", "How much you will be pushed.", 0.0).slider_max(1).visible({ let entity_push = entity_push.clone(); move || entity_push.get() }));
        let blocks = sg_general.add(boolean("blocks", "Prevents you from being pushed out of blocks.", true));
        let sinking = sg_general.add(boolean("sinking", "Prevents you from sinking in liquids.", false));
        let fishing = sg_general.add(boolean("fishing", "Prevents you from being pulled by fishing rods.", false));
        Set { knockback, knockback_horizontal, knockback_vertical, explosions, explosions_horizontal, explosions_vertical, liquids, liquids_horizontal, liquids_vertical, entity_push, entity_push_amount, blocks, sinking, fishing }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "velocity", "Prevents you from being moved by external forces."), Velocity::new);
}

super::shared!("velocity");

// ---- behaviour
struct Velocity {
    s: Set,
}

impl Velocity {
    fn new(settings: &Settings) -> Self {
        let s = Set::new(settings);
        share(&s);
        Velocity { s }
    }
}

/// EntityMixin's `push(Entity)`: what of a push away from an entity stays, on x and z.
pub fn entity_push() -> f64 {
    on().filter(|s| s.entity_push.get()).map_or(1.0, |s| s.entity_push_amount.get())
}
/// EntityFluidInteractionMixin: what of a current's push stays, on x and z, and on y.
pub fn liquids() -> [f64; 2] {
    on().filter(|s| s.liquids.get()).map_or([1.0; 2], |s| [s.liquids_horizontal.get(), s.liquids_vertical.get()])
}
/// LocalPlayerMixin's `moveTowardsClosestSpace`.
pub fn blocks() -> bool {
    on().is_some_and(|s| s.blocks.get())
}

impl Behaviour for Velocity {
    fn tick_post(&mut self, _: &Module, _: &mut dyn ClientHost) {
        if !self.s.sinking.get() || keys::is_down(keys::JUMP) || keys::is_down(keys::SHIFT) {
            return;
        }
        let Some(me) = me() else { return };
        let p = me.body();
        if (p.in_water || p.in_lava) && p.velocity[1] < 0.0 {
            me.set_velocity_y(0.0);
        }
    }
    fn packet_received(&mut self, _: &Module, me: Me, packet: &mut In) -> bool {
        match packet {
            In::Motion { id, velocity } if self.s.knockback.get() && *id == me.body().id => {
                let own = me.velocity();
                let part = [self.s.knockback_horizontal.get(), self.s.knockback_vertical.get(), self.s.knockback_horizontal.get()];
                for i in 0..3 {
                    velocity[i] = (velocity[i] - own[i]) * part[i] + own[i];
                }
            }
            In::Explode { knockback } if self.s.explosions.get() => {
                let (h, v) = (self.s.explosions_horizontal.get(), self.s.explosions_vertical.get());
                let k = knockback.unwrap_or_default();
                *knockback = Some([k[0] * h, k[1] * v, k[2] * h].map(|c| f64::from(c as f32)));
            }
            // FishingHookMixin: event 31 of a hook pulls the player it caught
            In::EntityEvent { id, event: 31 } if self.s.fishing.get() => {
                let host = me.host();
                return !host.entity(*id as u32).is_some_and(|e| crate::utils::kind(host, e) == "minecraft:fishing_bobber");
            }
            _ => {}
        }
        true
    }
}
