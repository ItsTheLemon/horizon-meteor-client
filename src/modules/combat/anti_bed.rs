//! `systems.modules.combat.AntiBed`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean};
use crate::{game, interact, inv, place, player, rotations};
use mod_api::ClientHost;

struct AntiBed {
    top: Setting<bool>,
    middle: Setting<bool>,
    bottom: Setting<bool>,
    only_in_hole: Setting<bool>,
    breaking: bool,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "anti-bed", "Places string to prevent beds being placed on you."),
        |settings: &Settings| {
            let g = settings.default_group();
            AntiBed {
                top: g.add(boolean("place-string-top", "Places string above you.", false)),
                middle: g.add(boolean("place-string-middle", "Places string in your upper hitbox.", true)),
                bottom: g.add(boolean("place-string-bottom", "Places string at your feet.", false)),
                only_in_hole: g.add(boolean(
                    "only-in-hole",
                    "Only functions when you are standing in a hole.",
                    true,
                )),
                breaking: false,
            }
        },
    );
}

fn string(host: &mut dyn ClientHost, pos: [i32; 3]) {
    if player::block_id(host, pos) != "minecraft:tripwire" {
        let string = inv::find_item_in_hotbar(host, &["minecraft:string"]);
        place::place_at(host, pos, string, Some(50), true, false, true);
    }
}

impl Behaviour for AntiBed {
    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        if self.only_in_hole.get() && !player::is_in_hole(host, true) {
            return;
        }
        let feet = player::block_position(host);
        let head = player::add(feet, [0, 1, 0]);
        let turn = |host: &dyn ClientHost, then: fn([i32; 3])| {
            let (yaw, pitch) = interact::angles_to(host, head).unwrap_or_default();
            rotations::rotate_then(yaw, pitch, 50, move |_| then(head));
        };
        if !self.breaking && player::block_id(host, head).ends_with("_bed") {
            turn(host, |head| {
                interact::destroy_action(head, [0, 1, 0], 0);
                interact::destroy_action(head, [0, 1, 0], 3);
            });
            self.breaking = true;
        } else if self.breaking {
            turn(host, |head| {
                game::abort_destroy(head);
                game::send_punch();
            });
            self.breaking = false;
        }
        if self.top.get() {
            string(host, player::add(feet, [0, 2, 0]));
        }
        if self.middle.get() {
            string(host, head);
        }
        if self.bottom.get() {
            string(host, feet);
        }
    }
}
