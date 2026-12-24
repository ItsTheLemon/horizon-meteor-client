//! `systems.modules.player.AntiAFK`.
use crate::game::{self, SwingMode};
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, int, strings};
use crate::{inv, keys, motion, rotations, utils};
use mod_api::{ClientHost, Hand};
use std::{cell::Cell, rc::Rc};

crate::meteor_enum!(
    enum SpinMode { Server => "Server", Client => "Client" }
);

#[derive(Default)]
struct Strafe {
    timer: Cell<i32>,
    direction: Cell<bool>,
}

struct AntiAfk {
    jump: Setting<bool>,
    swing: Setting<bool>,
    sneak: Setting<bool>,
    sneak_time: Setting<i32>,
    strafe: Setting<bool>,
    spin: Setting<bool>,
    spin_mode: Setting<SpinMode>,
    spin_speed: Setting<i32>,
    pitch: Setting<i32>,
    switch_hotbar: Setting<bool>,
    switch_delay: Setting<i32>,
    random_hotbar_slot: Setting<bool>,
    send_messages: Setting<bool>,
    random_message: Setting<bool>,
    delay: Setting<i32>,
    messages: Setting<Vec<String>>,
    message_timer: i32,
    message_i: usize,
    sneak_timer: i32,
    hotbar_timer: i32,
    strafing: Rc<Strafe>,
    last_yaw: f32,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "anti-afk", "Performs different actions to prevent getting kicked while AFK."),
        AntiAfk::new,
    );
}

/// `random.nextInt(bound)`.
fn next_int(bound: usize) -> usize {
    ((utils::random() * bound as f64) as usize).min(bound - 1)
}

fn on(s: &Setting<bool>) -> impl Fn() -> bool + 'static {
    let s = s.clone();
    move || s.get()
}

impl AntiAfk {
    fn new(settings: &Settings) -> Self {
        let actions = settings.group("Actions");
        let sg_messages = settings.group("Messages");
        let strafing = Rc::new(Strafe::default());
        let jump = actions.add(boolean("jump", "Jump randomly.", true));
        let swing = actions.add(boolean("swing", "Swings your hand.", false));
        let sneak = actions.add(boolean("sneak", "Sneaks and unsneaks quickly.", false));
        let sneak_time = actions.add(
            int("sneak-time", "How many ticks to stay sneaked.", 5).min(1).slider_min(1).visible(on(&sneak)),
        );
        let changed = strafing.clone();
        let strafe = actions.add(boolean("strafe", "Strafe right and left.", false).on_changed(move |_| {
            changed.timer.set(0);
            changed.direction.set(false);
            if crate::modules::is_active("anti-afk") {
                keys::set_down(keys::LEFT, false);
                keys::set_down(keys::RIGHT, false);
            }
        }));
        let spin = actions.add(boolean("spin", "Spins the player in place.", true));
        let spin_mode =
            actions.add(SpinMode::setting("spin-mode", "The method of rotating.", SpinMode::Server).visible(on(&spin)));
        let spin_speed = actions.add(int("speed", "The speed to spin you.", 7).visible(on(&spin)));
        let (spins, mode) = (spin.clone(), spin_mode.clone());
        let pitch = actions.add(
            int("pitch", "The pitch to send to the server.", 0)
                .range(-90, 90)
                .slider(-90, 90)
                .visible(move || spins.get() && mode.get() == SpinMode::Server),
        );
        let switch_hotbar = actions.add(boolean(
            "switch-hotbar",
            "Randomly switches active hotbar slots to avoid AFK detection.",
            false,
        ));
        let switch_delay = actions.add(
            int("switch-delay", "The delay between hotbar switches in seconds.", 5)
                .min(1)
                .slider_max(30)
                .visible(on(&switch_hotbar)),
        );
        let random_hotbar_slot = actions.add(
            boolean("random-slot", "Switches to a completely random slot instead of sequential.", true)
                .visible(on(&switch_hotbar)),
        );
        let send_messages =
            sg_messages.add(boolean("send-messages", "Sends messages to prevent getting kicked for AFK.", false));
        let random_message = sg_messages.add(
            boolean("random", "Selects a random message from your message list.", false).visible(on(&send_messages)),
        );
        let delay = sg_messages.add(
            int("delay", "The delay between specified messages in seconds.", 15)
                .min(0)
                .slider_max(30)
                .visible(on(&send_messages)),
        );
        let messages = sg_messages.add(
            strings("messages", "The messages to choose from.", &["Meteor on top!", "Meteor on crack!"])
                .visible(on(&send_messages)),
        );
        AntiAfk {
            jump,
            swing,
            sneak,
            sneak_time,
            strafe,
            spin,
            spin_mode,
            spin_speed,
            pitch,
            switch_hotbar,
            switch_delay,
            random_hotbar_slot,
            send_messages,
            random_message,
            delay,
            messages,
            message_timer: 0,
            message_i: 0,
            sneak_timer: 0,
            hotbar_timer: 0,
            strafing,
            last_yaw: 0.0,
        }
    }
}

impl Behaviour for AntiAfk {
    fn on_activate(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if self.send_messages.get() && self.messages.with(|l| l.is_empty()) {
            m.warning(host, "Message list is empty, disabling messages...");
            self.send_messages.set(false);
        }
        self.last_yaw = motion::body().map_or(0.0, |p| p.yaw);
        self.message_timer = self.delay.get() * 20;
        self.hotbar_timer = self.switch_delay.get() * 20;
    }

    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        if self.strafe.get() {
            keys::set_down(keys::LEFT, false);
            keys::set_down(keys::RIGHT, false);
        }
    }

    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let Some(me) = motion::body() else { return };
        if self.jump.get() {
            if keys::is_down(keys::JUMP) {
                keys::set_down(keys::JUMP, false);
            } else if me.on_ground && next_int(99) == 0 {
                keys::set_down(keys::JUMP, true);
            }
        }
        if self.swing.get() && next_int(99) == 0 {
            let offhand = host.local_item_use().is_some_and(|u| u.hand == Hand::Off);
            game::attack_swing(offhand, SwingMode::Both);
        }
        if self.sneak.get() {
            let timer = self.sneak_timer;
            self.sneak_timer += 1;
            if timer >= self.sneak_time.get() {
                keys::set_down(keys::SHIFT, false);
                if next_int(99) == 0 {
                    self.sneak_timer = 0; // Sneak after ~5 seconds
                }
            } else {
                keys::set_down(keys::SHIFT, true);
            }
        }
        if self.strafe.get() {
            let timer = self.strafing.timer.get();
            self.strafing.timer.set(timer - 1);
            if timer <= 0 {
                let direction = self.strafing.direction.get();
                keys::set_down(keys::LEFT, !direction);
                keys::set_down(keys::RIGHT, direction);
                self.strafing.direction.set(!direction);
                self.strafing.timer.set(20);
            }
        }
        if self.spin.get() {
            self.last_yaw += self.spin_speed.get() as f32;
            match self.spin_mode.get() {
                SpinMode::Client => game::set_look([self.last_yaw, game::look()[1]]),
                SpinMode::Server => rotations::rotate(f64::from(self.last_yaw), f64::from(self.pitch.get()), -15),
            }
        }
        if self.switch_hotbar.get() {
            let timer = self.hotbar_timer;
            self.hotbar_timer -= 1;
            if timer <= 0 {
                let current = inv::selected(&*host);
                let next = if self.random_hotbar_slot.get() {
                    loop {
                        let next = next_int(9) as i32;
                        if next != current {
                            break next;
                        }
                    }
                } else {
                    (current + 1) % 9
                };
                inv::swap(&*host, next, false);
                self.hotbar_timer = self.switch_delay.get() * 20;
            }
        }
        let messages = self.messages.get();
        if self.send_messages.get() && !messages.is_empty() {
            let timer = self.message_timer;
            self.message_timer -= 1;
            if timer <= 0 {
                if self.random_message.get() {
                    self.message_i = next_int(messages.len());
                } else {
                    self.message_i += 1;
                    if self.message_i >= messages.len() {
                        self.message_i = 0;
                    }
                }
                crate::chat::send_player_msg(host, &messages[self.message_i], true);
                self.message_timer = self.delay.get() * 20;
            }
        }
    }
}
