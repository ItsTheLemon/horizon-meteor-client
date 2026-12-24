//! `systems.modules.world.EndermanLook`. A client mod can't read an enderman's `isCreepy`, so
//! every enderman counts as calm: `At` stares at all of them and `stun-hostiles` never fires.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean};
use crate::utils;
use mod_api::{ClientHost, EntityRef, Hand, Identifier};

crate::meteor_enum!(
    pub enum LookMode { At => "At", Away => "Away" }
);

struct EndermanLook {
    mode: Setting<LookMode>,
    stun: Setting<bool>,
}

pub fn register() {
    crate::modules::add(
        Info::new(
            Category::World,
            "enderman-look",
            "Either looks at all Endermen or prevents you from looking at Endermen.",
        ),
        |settings: &Settings| {
            let g = settings.default_group();
            let mode = g.add(LookMode::setting("look-mode", "How this module behaves.", LookMode::Away));
            let m = mode.clone();
            let stun = g.add(
                boolean("stun-hostiles", "Automatically stares at hostile endermen to stun them in place.", true)
                    .visible(move || m.get() == LookMode::Away),
            );
            EndermanLook { mode, stun }
        },
    );
}

/// `Player.hasLineOfSight`: eyes to eyes, within 128, past block colliders.
fn sees(host: &dyn ClientHost, from: [f64; 3], to: [f64; 3]) -> bool {
    utils::squared_distance(from, to) <= 128.0 * 128.0
        && host
            .client_session()
            .client_level()
            .and_then(|l| l.clip(host, from, to, mod_api::ClipBlock::Collider, mod_api::ClipFluid::None))
            .is_some_and(|hit| hit.miss)
}

fn eyes(host: &dyn ClientHost, e: EntityRef) -> Option<[f64; 3]> {
    let mut p = e.position(host)?;
    p[1] += e.eye_height(host)?;
    Some(p)
}

impl Behaviour for EndermanLook {
    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let Some(player) = utils::player_entity(host) else { return };
        let carved = Identifier::parse("minecraft:carved_pumpkin").ok().and_then(|i| host.item_key(&i));
        // `ItemTags.GAZE_DISGUISE_EQUIPMENT` holds the carved pumpkin
        let disguised = host
            .living(player)
            .and_then(|l| l.equipment(host, mod_api::EquipmentSlot::Head))
            .is_some_and(|s| Some(s.item()) == carved && s.count() > 0);
        if disguised || crate::interact::is_creative(host) {
            return;
        }
        let (Some(feet), Some(eye)) = (player.position(host), eyes(host, player)) else { return };
        let [yaw, pitch] = player.rotation(host).unwrap_or_default();
        let (yaw_rad, pitch_rad) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
        let view = [-yaw_rad.sin() * pitch_rad.cos(), -pitch_rad.sin(), yaw_rad.cos() * pitch_rad.cos()];
        for enderman in utils::entities(host) {
            if utils::kind(host, enderman) != "minecraft:enderman" || enderman.is_alive(host) == Some(false) {
                continue;
            }
            let (Some(pos), Some(target)) = (enderman.position(host), eyes(host, enderman)) else { continue };
            if !sees(host, eye, target) {
                continue;
            }
            // `Rotations.getYaw(entity)`, `getPitch(entity, Target.Head)`
            let d = [pos[0] - feet[0], target[1] - eye[1], pos[2] - feet[2]];
            let look_yaw = d[2].atan2(d[0]).to_degrees() - 90.0;
            let look_pitch = -d[1].atan2(d[0].hypot(d[2])).to_degrees();
            let creepy = crate::interact::mob_flags(enderman).is_some_and(|f| f.creepy);
            match self.mode.get() {
                LookMode::Away if creepy && self.stun.get() => crate::rotations::rotate(look_yaw, look_pitch, -75),
                LookMode::Away => {
                    // `angleCheck`
                    let to = [pos[0] - feet[0], target[1] - eye[1], pos[2] - feet[2]];
                    let length = to.iter().map(|v| v * v).sum::<f64>().sqrt();
                    let dot: f64 = (0..3).map(|a| view[a] * to[a] / length).sum();
                    if dot > 1.0 - 0.025 / length {
                        crate::rotations::rotate(f64::from(yaw), 90.0, -75);
                    }
                }
                LookMode::At => {
                    if !creepy {
                        crate::rotations::rotate(look_yaw, look_pitch, -75);
                    }
                }
            }
        }
    }
}
