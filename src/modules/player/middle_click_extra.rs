//! `systems.modules.player.MiddleClickExtra`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, string};
use crate::systems::friends;
use crate::{game, inv, player_ops, utils};
use mod_api::{ClientHost, CrosshairTarget};
use std::cell::Cell;

crate::meteor_enum!(
    enum Mode {
        Pearl => "Pearl",
        Xp => "XP",
        Rocket => "Rocket",
        WindCharge => "WindCharge",
        Bow => "Bow",
        Gap => "Gap",
        EGap => "EGap",
        Chorus => "Chorus",
        AddFriend => "AddFriend",
    }
);

impl Mode {
    fn item(self) -> &'static str {
        match self {
            Mode::Pearl => "minecraft:ender_pearl",
            Mode::Xp => "minecraft:experience_bottle",
            Mode::Rocket => "minecraft:firework_rocket",
            Mode::WindCharge => "minecraft:wind_charge",
            Mode::Bow => "minecraft:bow",
            Mode::Gap => "minecraft:golden_apple",
            Mode::EGap => "minecraft:enchanted_golden_apple",
            Mode::Chorus => "minecraft:chorus_fruit",
            Mode::AddFriend => "",
        }
    }
    fn immediate(self) -> bool {
        !matches!(self, Mode::Bow | Mode::Gap | Mode::EGap | Mode::Chorus)
    }
}

thread_local! {
    /// A `ServerboundSetCarriedItemPacket` went out since the use began.
    static CARRIED: Cell<bool> = const { Cell::new(false) };
}

/// From the packet's send.
pub fn carried_sent() {
    CARRIED.set(true);
}

struct MiddleClickExtra {
    mode: Setting<Mode>,
    message: Setting<bool>,
    friend_message: Setting<String>,
    quick_swap: Setting<bool>,
    swap_back: Setting<bool>,
    disable_in_creative: Setting<bool>,
    notify: Setting<bool>,
    /// A click waits for the tick, where the game takes orders.
    clicked: bool,
    is_using: bool,
    was_held: bool,
    item_slot: i32,
    selected_slot: i32,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "middle-click-extra", "Perform various actions when you middle click."),
        MiddleClickExtra::new,
    );
}

impl MiddleClickExtra {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let mode = g.add(Mode::setting("mode", "Which item to use when you middle click.", Mode::Pearl));
        let friend = |m: &Setting<Mode>| {
            let m = m.clone();
            move || m.get() == Mode::AddFriend
        };
        let item = |m: &Setting<Mode>| {
            let m = m.clone();
            move || m.get() != Mode::AddFriend
        };
        let message = g.add(
            boolean("send-message", "Sends a message when you add a player as a friend.", false).visible(friend(&mode)),
        );
        let friend_message = g.add(
            string(
                "message-to-send",
                "Message to send when you add a player as a friend (use %player for the player's name)",
                "/msg %player I just friended you on Meteor.",
            )
            .visible(friend(&mode)),
        );
        let quick_swap = g.add(
            boolean(
                "quick-swap",
                "Allows you to use items in your inventory by simulating hotbar key presses. May get flagged by anticheats.",
                false,
            )
            .visible(item(&mode)),
        );
        let (item_mode, quick) = (item(&mode), quick_swap.clone());
        let swap_back = g.add(
            boolean("swap-back", "Swap back to your original slot when you finish using an item.", false)
                .visible(move || item_mode() && !quick.get()),
        );
        let disable_in_creative =
            g.add(boolean("disable-in-creative", "Middle click action is disabled in Creative mode.", true));
        let notify = g.add(
            boolean("notify", "Notifies you when you do not have the specified item in your hotbar.", true)
                .visible(item(&mode)),
        );
        MiddleClickExtra {
            mode,
            message,
            friend_message,
            quick_swap,
            swap_back,
            disable_in_creative,
            notify,
            clicked: false,
            is_using: false,
            was_held: false,
            item_slot: 0,
            selected_slot: 0,
        }
    }

    fn click(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let mode = self.mode.get();
        if mode == Mode::AddFriend {
            let Some(CrosshairTarget::Entity { entity, .. }) = host.crosshair_target() else { return };
            if !utils::is_player(&*host, entity) {
                return;
            }
            let name = utils::entity_name(&*host, entity);
            if !friends::is_friend(&name) {
                friends::add(&name);
                m.info(host, &format!("Added {name} to friends"));
                if self.message.get() {
                    crate::chat::send_player_msg(host, &self.friend_message.get().replace("%player", &name), true);
                }
            } else {
                friends::remove(&name);
                m.info(host, &format!("Removed {name} from friends"));
            }
            return;
        }
        let view = &*host;
        let result = inv::find(view, &|s| inv::is(view, s, mode.item()));
        if !result.found() || (!result.is_hotbar() && !self.quick_swap.get()) {
            if self.notify.get() {
                m.warning(host, "Unable to find specified item.");
            }
            return;
        }
        self.selected_slot = inv::selected(&*host);
        self.item_slot = result.slot;
        self.was_held = result.slot == self.selected_slot;
        if !self.was_held {
            if self.quick_swap.get() {
                self.quick(host);
            } else {
                inv::swap(&*host, result.slot, self.swap_back.get());
            }
        }
        if mode.immediate() {
            game::use_item(false);
            self.back(host, false);
        } else {
            game::sync_carried();
            CARRIED.set(false);
            player_ops::set_key("key.use", true);
            self.is_using = true;
        }
    }

    fn quick(&self, host: &mut dyn ClientHost) {
        if let Some(slot) = inv::slot_id(&*host, self.item_slot) {
            inv::quick_swap(host, self.selected_slot as u8, slot);
        }
    }

    fn stop_if_using(&mut self, host: &mut dyn ClientHost, was_cancelled: bool) {
        if self.is_using {
            self.back(host, was_cancelled);
            player_ops::set_key("key.use", false);
            self.is_using = false;
        }
    }

    fn back(&self, host: &mut dyn ClientHost, was_cancelled: bool) {
        if self.was_held {
            return;
        }
        if self.quick_swap.get() {
            self.quick(host);
        } else if self.swap_back.get() && !was_cancelled {
            inv::swap_back(&*host);
        }
    }
}

impl Behaviour for MiddleClickExtra {
    fn on_deactivate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        self.stop_if_using(host, false);
    }

    fn mouse_button(&mut self, _: &Module, host: &mut dyn ClientHost, key: &str, pressed: bool) {
        if !pressed || key != "key.mouse.middle" || host.current_screen().is_some() {
            return;
        }
        let creative = utils::me(&*host).and_then(|e| utils::game_mode(&*host, e)) == Some(mod_api::GameMode::Creative);
        if !(self.disable_in_creative.get() && creative) {
            self.clicked = true;
        }
    }

    fn tick_priorities(&self) -> &'static [i32] {
        &[10_000, 0]
    }

    fn tick_pre_at(&mut self, m: &Module, host: &mut dyn ClientHost, priority: i32) {
        if priority != 0 {
            // `PacketEvent.Send`: a slot changed since the last tick is sent before the keys are read
            if self.is_using && (CARRIED.take() || inv::selected(&*host) != self.held_slot()) {
                self.stop_if_using(host, true);
            }
            if std::mem::take(&mut self.clicked) {
                self.click(m, host);
            }
            return;
        }
        if !self.is_using {
            return;
        }
        // `BowItem.getPowerForTime(ticks) < 1`: a full draw takes 20 ticks
        let view = &*host;
        let drawn = inv::is(view, inv::stack(view, inv::selected(view)).as_ref(), "minecraft:bow")
            && host.local_item_use().is_some_and(|u| u.ticks_used >= 20);
        player_ops::set_key("key.use", !drawn);
    }

    fn using_ended(&mut self, _: &Module, host: &mut dyn ClientHost) {
        self.stop_if_using(host, false);
    }
}

impl MiddleClickExtra {
    /// The slot in the hand while the item is used.
    fn held_slot(&self) -> i32 {
        if self.quick_swap.get() { self.selected_slot } else { self.item_slot }
    }
}
