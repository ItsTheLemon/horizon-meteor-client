//! `systems.modules.render.Trail`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, list};
use mod_api::{ClientHost, ParticleKey, ParticleOptions};
use std::cell::RefCell;
use std::collections::HashMap;

/// The 26.3 particle types that need no extra data (`SimpleParticleType`).
const SIMPLE: &str = "angry_villager ash bubble bubble_column_up bubble_pop campfire_cosy_smoke campfire_signal_smoke \
cherry_leaves cloud composter copper_fire_flame crimson_spore crit current_down damage_indicator dolphin dripping_honey \
dripping_lava dripping_obsidian_tear dripping_water dripping_dripstone_lava dripping_dripstone_water dust_plume \
egg_crack electric_spark elder_guardian enchant enchanted_hit end_rod explosion explosion_emitter falling_honey \
falling_lava falling_nectar falling_obsidian_tear falling_spore_blossom falling_water falling_dripstone_lava \
falling_dripstone_water firefly firework fishing flame glow glow_squid_ink gust gust_emitter_large gust_emitter_small \
happy_villager heart infested item_cobweb item_slime item_snowball landing_honey landing_lava landing_obsidian_tear \
large_smoke lava mycelium nautilus note ominous_spawning pale_oak_leaves poof portal raid_omen rain reverse_portal \
scrape small_flame small_gust smoke sneeze snowflake sonic_boom soul soul_fire_flame spit splash spore_blossom_air \
squid_ink sweep_attack totem_of_undying trial_omen trial_spawner_detection trial_spawner_detection_ominous underwater \
vault_connection warped_spore wax_off wax_on white_ash white_smoke witch";

thread_local! {
    static KEYS: RefCell<HashMap<String, ParticleKey>> = RefCell::default();
}

pub fn register_keys(r: &mut dyn mod_api::Registrar) {
    for name in SIMPLE.split_whitespace() {
        let id = format!("minecraft:{name}");
        let key = r.particle_key(&id);
        KEYS.with_borrow_mut(|k| k.insert(id, key));
    }
}

struct Trail {
    particles: Setting<Vec<String>>,
    pause: Setting<bool>,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Render, "trail", "Renders a customizable trail behind your player."), Trail::new);
}

impl Trail {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        Trail {
            particles: g.add(list(
                ListOf::ParticleType,
                "particles",
                "Particles to draw.",
                &["minecraft:dripping_obsidian_tear", "minecraft:campfire_cosy_smoke"],
            )),
            pause: g.add(boolean(
                "pause-when-stationary",
                "Whether or not to add particles when you are not moving.",
                true,
            )),
        }
    }
}

impl Behaviour for Trail {
    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let Some(e) = crate::utils::me(host) else { return };
        let Some(p) = e.position(host) else { return };
        if self.pause.get() && e.previous_position(host) == Some(p) {
            return;
        }
        for id in self.particles.get() {
            if let Some(key) = KEYS.with_borrow(|k| k.get(&id).copied()) {
                host.add_particle(&ParticleOptions::simple(key), p, [0.0; 3]);
            }
        }
    }
}
