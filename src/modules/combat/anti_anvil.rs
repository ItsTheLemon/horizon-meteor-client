//! `systems.modules.combat.AntiAnvil`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean};
use crate::{interact, inv, place, player};
use mod_api::ClientHost;

struct AntiAnvil {
    swing: Setting<bool>,
    rotate: Setting<bool>,
}

pub fn register() {
    crate::modules::add(
        Info::new(
            Category::Combat,
            "anti-anvil",
            "Automatically prevents Auto Anvil by placing between you and the anvil.",
        ),
        |settings: &Settings| {
            let g = settings.default_group();
            AntiAnvil {
                swing: g.add(boolean("swing", "Swings your hand client-side when placing.", true)),
                rotate: g.add(boolean("rotate", "Makes you rotate when placing.", true)),
            }
        },
    );
}

pub fn is_air(host: &dyn ClientHost, pos: [i32; 3]) -> bool {
    matches!(player::block_id(host, pos).as_str(), "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

impl Behaviour for AntiAnvil {
    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        let feet = player::block_position(host);
        let reach = interact::block_reach(host);
        for i in (0..).take_while(|&i| f64::from(i) <= reach) {
            let pos = player::add(feet, [0, i + 3, 0]);
            let below = player::add(pos, [0, -1, 0]);
            if player::block_id(host, pos) == "minecraft:anvil" && is_air(host, below) {
                let obsidian = inv::find_item_in_hotbar(host, &["minecraft:obsidian"]);
                let rotate = self.rotate.get().then_some(15);
                if place::place_at(host, below, obsidian, rotate, self.swing.get(), true, true) {
                    break;
                }
            }
        }
    }
}
