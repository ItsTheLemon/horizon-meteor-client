//! `systems.modules.player.EXPThrower`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::{game, inv, rotations};
use mod_api::{ClientHost, Hand};

struct ExpThrower;

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "exp-thrower", "Automatically throws XP bottles from your hotbar."),
        |_| ExpThrower,
    );
}

impl Behaviour for ExpThrower {
    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let view = &*host;
        let exp = inv::find_in_hotbar(view, &|s| inv::is(view, s, "minecraft:experience_bottle"));
        if !exp.found() {
            return;
        }
        rotations::rotate_then(f64::from(game::look()[0]), 90.0, 0, move |host| match exp.hand(&*host) {
            Some(hand) => {
                game::use_item(hand == Hand::Off);
            }
            None => {
                inv::swap(&*host, exp.slot, true);
                game::use_item(false);
                inv::swap_back(&*host);
            }
        });
    }
}
