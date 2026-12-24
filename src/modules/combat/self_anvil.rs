//! `systems.modules.combat.SelfAnvil`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::Settings;
use crate::{inv, place, player};
use mod_api::ClientHost;

struct SelfAnvil;

pub fn register() {
    crate::modules::add(
        Info::new(
            Category::Combat,
            "self-anvil",
            "Automatically places an anvil on you to prevent other players from going into your hole.",
        ),
        |_: &Settings| SelfAnvil,
    );
}

impl Behaviour for SelfAnvil {
    fn screen_opening(&mut self, _m: &Module, _host: &dyn ClientHost, menu: Option<&str>) -> bool {
        menu == Some("minecraft:anvil")
    }

    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let anvil = inv::find_in_hotbar(host, &|s| super::is_anvil(host, s));
        let at = player::add(player::block_position(host), [0, 2, 0]);
        if place::place_at(host, at, anvil, Some(0), true, true, true) {
            m.queue_toggle();
        }
    }
}
