//! `systems.modules.player.AutoClicker`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::player_ops;
use crate::settings::{Setting, Settings, boolean, int};
use mod_api::ClientHost;

crate::meteor_enum!(
    enum Mode { Disabled => "Disabled", Hold => "Hold", Press => "Press" }
);

struct AutoClicker {
    in_screens: Setting<bool>,
    left_click_mode: Setting<Mode>,
    left_click_delay: Setting<i32>,
    right_click_mode: Setting<Mode>,
    right_click_delay: Setting<i32>,

    right_click_timer: i32,
    left_click_timer: i32,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Player, "auto-clicker", "Automatically clicks."), AutoClicker::new);
}

impl AutoClicker {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let in_screens = g.add(boolean("while-in-screens", "Whether to click while a screen is open.", true));
        let left_click_mode =
            g.add(Mode::setting("mode-left", "The method of clicking for left clicks.", Mode::Press));
        let mode = left_click_mode.clone();
        let left_click_delay = g.add(
            int("delay-left", "The amount of delay between left clicks in ticks.", 2)
                .min(0)
                .slider_max(60)
                .visible(move || mode.get() == Mode::Press),
        );
        let right_click_mode =
            g.add(Mode::setting("mode-right", "The method of clicking for right clicks.", Mode::Press));
        let mode = right_click_mode.clone();
        let right_click_delay = g.add(
            int("delay-right", "The amount of delay between right clicks in ticks.", 2)
                .min(0)
                .slider_max(60)
                .visible(move || mode.get() == Mode::Press),
        );
        AutoClicker {
            in_screens,
            left_click_mode,
            left_click_delay,
            right_click_mode,
            right_click_delay,
            right_click_timer: 0,
            left_click_timer: 0,
        }
    }
}

fn release_keys() {
    player_ops::soon(|| {
        player_ops::set_key("key.attack", false);
        player_ops::set_key("key.use", false);
    });
}

impl Behaviour for AutoClicker {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.right_click_timer = 0;
        self.left_click_timer = 0;
        release_keys();
    }

    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        release_keys();
    }

    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if !self.in_screens.get() && crate::screen_id(&*host).is_some() {
            return;
        }
        match self.left_click_mode.get() {
            Mode::Disabled => {}
            Mode::Hold => player_ops::set_key("key.attack", true),
            Mode::Press => {
                self.left_click_timer += 1;
                if self.left_click_timer > self.left_click_delay.get() {
                    player_ops::left_click();
                    self.left_click_timer = 0;
                }
            }
        }
        match self.right_click_mode.get() {
            Mode::Disabled => {}
            Mode::Hold => player_ops::set_key("key.use", true),
            Mode::Press => {
                self.right_click_timer += 1;
                if self.right_click_timer > self.right_click_delay.get() {
                    player_ops::right_click();
                    self.right_click_timer = 0;
                }
            }
        }
    }
}
