//! `systems.modules.combat.SelfWeb`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, int};
use crate::utils::SortPriority;
use crate::{inv, place, player};
use mod_api::ClientHost;

crate::meteor_enum! {
    pub enum Mode { Normal => "Normal", Smart => "Smart" }
}

struct SelfWeb {
    mode: Setting<Mode>,
    range: Setting<i32>,
    doubles: Setting<bool>,
    turn_off: Setting<bool>,
    rotate: Setting<bool>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "self-web", "Automatically places webs on you."),
        SelfWeb::new,
    );
}

impl SelfWeb {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let mode = g.add(Mode::setting("mode", "The mode to use for selfweb.", Mode::Normal));
        let shown = mode.clone();
        SelfWeb {
            mode,
            range: g.add(
                int(
                    "range",
                    "How far away the player has to be from you to place webs. Requires Mode to Smart.",
                    3,
                )
                .min(1)
                .slider(1, 7)
                .visible(move || shown.get() == Mode::Smart),
            ),
            doubles: g.add(boolean("double-place", "Places webs in your upper hitbox as well.", false)),
            turn_off: g.add(boolean("auto-toggle", "Toggles off after placing the webs.", true)),
            rotate: g.add(boolean("rotate", "Forces you to rotate downwards when placing webs.", true)),
        }
    }
}

impl Behaviour for SelfWeb {
    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if self.mode.get() == Mode::Smart
            && player::player_target(host, f64::from(self.range.get()), SortPriority::LowestDistance).is_none()
        {
            return;
        }
        let web = inv::find_item_in_hotbar(host, &["minecraft:cobweb"]);
        let rotate = self.rotate.get().then_some(0);
        let pos = player::block_position(host);
        place::place_at(host, pos, web, rotate, true, false, true);
        if self.doubles.get() {
            place::place_at(host, player::add(pos, [0, 1, 0]), web, rotate, true, false, true);
        }
        if self.turn_off.get() {
            m.queue_toggle();
        }
    }
}
