//! `systems.modules.combat.AutoAnvil`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, double, int};
use crate::utils::{self, SortPriority};
use crate::{inv, mobs, place, player};
use mod_api::{ClientHost, EntityRef, EquipmentSlot};

struct AutoAnvil {
    range: Setting<f64>,
    priority: Setting<SortPriority>,
    height: Setting<i32>,
    delay: Setting<i32>,
    place_button: Setting<bool>,
    multi_place: Setting<bool>,
    toggle_on_break: Setting<bool>,
    rotate: Setting<bool>,
    target: Option<EntityRef>,
    name: Option<String>,
    timer: i32,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "auto-anvil", "Automatically places anvils above players to destroy helmets."),
        AutoAnvil::new,
    );
}

/// `BasePressurePlateBlock` or `ButtonBlock`.
fn is_floor_block(host: &dyn ClientHost, stack: Option<&mod_api::ItemStack>) -> bool {
    let block = stack.and_then(|s| place::block_of(host, s));
    block.is_some_and(|b| b.ends_with("_pressure_plate") || b.ends_with("_button"))
}

impl AutoAnvil {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        AutoAnvil {
            range: g.add(double("target-range", "The radius in which players get targeted.", 4.0).min(0).slider_max(5)),
            priority: g.add(SortPriority::setting(
                "target-priority",
                "How to select the player to target.",
                SortPriority::LowestHealth,
            )),
            height: g.add(int("height", "The height to place anvils at.", 2).range(0, 5).slider_max(5)),
            delay: g.add(int("delay", "The delay in between anvil placements.", 10).min(0).slider_max(50)),
            place_button: g.add(boolean(
                "place-at-feet",
                "Automatically places a button or pressure plate at the targets feet to break the anvils.",
                true,
            )),
            multi_place: g.add(boolean("multi-place", "Places multiple anvils at once.", true)),
            toggle_on_break: g.add(boolean(
                "toggle-on-break",
                "Toggles when the target's helmet slot is empty.",
                false,
            )),
            rotate: g.add(boolean(
                "rotate",
                "Automatically rotates towards the position anvils/pressure plates/buttons are placed.",
                true,
            )),
            target: None,
            name: None,
            timer: 0,
        }
    }
}

impl Behaviour for AutoAnvil {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.timer = 0;
        self.target = None;
        self.name = None;
    }

    fn screen_opening(&mut self, _m: &Module, _host: &dyn ClientHost, menu: Option<&str>) -> bool {
        menu == Some("minecraft:anvil")
    }

    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        // one that is gone keeps what it wore in Java, and is replaced below
        let bare = |t: EntityRef| {
            t.position(host).is_some() && mobs::equipment(host, t, EquipmentSlot::Head).is_none_or(|s| s.count() == 0)
        };
        if self.toggle_on_break.get() && self.target.is_some_and(bare) {
            m.error(host, "Target head slot is empty... disabling.");
            m.queue_toggle();
            return;
        }
        let range = self.range.get();
        if player::is_bad_target(host, self.target, range) {
            self.target = player::player_target(host, range, self.priority.get());
            self.name = self.target.map(|t| utils::entity_name(host, t));
            if player::is_bad_target(host, self.target, range) {
                return;
            }
        }
        let Some(at) = self.target.and_then(|t| t.position(host)) else { return };
        let feet = at.map(|c| c.floor() as i32);
        let rotate = self.rotate.get().then_some(0);
        if self.place_button.get() {
            let floor = inv::find_in_hotbar(host, &|s| is_floor_block(host, s));
            place::place_at(host, feet, floor, rotate, true, false, true);
        }
        if self.timer < self.delay.get() {
            self.timer += 1;
            return;
        }
        self.timer = 0;
        let anvil = inv::find_in_hotbar(host, &|s| super::is_anvil(host, s));
        if !anvil.found() {
            return;
        }
        // Java also looks for a block in the way here, but only leaves its own loop over that
        for i in (2..=self.height.get()).rev() {
            let pos = player::add(feet, [0, 1 + i, 0]);
            if place::place_at(host, pos, anvil, rotate, true, true, true) && !self.multi_place.get() {
                break;
            }
        }
    }

    fn info_string(&self) -> Option<String> {
        self.name.clone()
    }
}
