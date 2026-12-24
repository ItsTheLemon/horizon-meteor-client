//! `systems.modules.movement.ElytraBoost`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{self, Me};
use crate::settings::{Keybind, Setting, Settings, boolean, int, keybind};
use mod_api::{ClientHost, ClipBlock, ClipFluid, EquipmentSlot};
use std::cell::RefCell;

#[derive(Clone)]
struct Set {
    dont_consume_firework: Setting<bool>,
    firework_level: Setting<i32>,
    play_sound: Setting<bool>,
    keybind: Setting<Keybind>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let dont_consume_firework = sg_general.add(boolean("anti-consume", "Prevents fireworks from being consumed when using Elytra Boost.", true));
        let firework_level = sg_general.add(int("firework-duration", "The duration of the firework.", 0).range(0, 255).slider_max(255));
        let play_sound = sg_general.add(boolean("play-sound", "Plays the firework sound when a boost is triggered.", true));
        let keybind = sg_general.add(keybind("keybind", "The keybind to boost.", Keybind::none()).action(boost));
        Set { dont_consume_firework, firework_level, play_sound, keybind }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "elytra-boost", "Boosts your elytra as if you used a firework."), ElytraBoost::new);
}

// ---- behaviour
super::shared!("elytra-boost");

thread_local! {
    /// `fireworks`: the rockets this module made.
    static FIREWORKS: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

struct ElytraBoost {
    s: Set,
}

impl ElytraBoost {
    fn new(settings: &Settings) -> Self {
        let s = Set::new(settings);
        share(&s);
        ElytraBoost { s }
    }
}

fn boost() {
    let (Some(me), Some(s)) = (motion::me(), on()) else { return };
    if me.body().fall_flying && me.host().current_screen().is_none() {
        let id = me.boost(s.firework_level.get() as u8, s.play_sound.get());
        FIREWORKS.with_borrow_mut(|f| f.push(id));
    }
}

impl Behaviour for ElytraBoost {
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        // their `isFirework` is over: the client moves them on but nothing here removes them any more
        FIREWORKS.with_borrow_mut(Vec::clear);
    }
    fn use_item_event(&mut self, _: &Module, me: Me, offhand: bool, answer: &mut Option<bool>) {
        let host = me.host();
        let stack = if offhand {
            crate::utils::me(host).and_then(|e| crate::mobs::equipment(host, e, EquipmentSlot::OffHand))
        } else {
            crate::inv::main_hand(host)
        };
        if stack.is_some_and(|s| s.item().id(host) == "minecraft:firework_rocket") && self.s.dont_consume_firework.get() {
            *answer = Some(false);
            boost();
        }
    }
    fn tick_post(&mut self, _: &Module, _: &mut dyn ClientHost) {
        let Some(me) = motion::me() else { return };
        FIREWORKS.with_borrow_mut(|f| f.retain(|id| !spent(me, *id)));
    }
}

/// FireworkRocketEntityMixin on a rocket of this module: it is discarded when its life is over or when it
/// hits something. Whether it is gone.
fn spent(me: Me, id: u32) -> bool {
    let Some(r) = me.rocket(id) else { return true };
    let to = std::array::from_fn(|i| r.pos[i] + r.velocity[i]);
    let gone = r.life > r.lifetime || me.clip(r.pos, to, ClipBlock::Collider, ClipFluid::None).is_some();
    if gone {
        me.remove_entity(id);
    }
    gone
}
