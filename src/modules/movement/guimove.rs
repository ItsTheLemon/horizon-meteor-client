//! `systems.modules.movement.GUIMove`.
use crate::keys;
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{self, me};
use crate::settings::{Setting, Settings, boolean, double};
use mod_api::ClientHost;

crate::meteor_enum!(
    pub enum Screens { GUI => "GUI", Inventory => "Inventory", Both => "Both" }
);

#[derive(Clone)]
struct Set {
    screens: Setting<Screens>,
    jump: Setting<bool>,
    sneak: Setting<bool>,
    sprint: Setting<bool>,
    arrows_rotate: Setting<bool>,
    rotate_speed: Setting<f64>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let screens = sg_general.add(Screens::setting("guis", "Which GUIs to move in.", Screens::Inventory));
        let jump = sg_general.add(boolean("jump", "Allows you to jump while in GUIs.", true).on_changed(|on| release(*on, keys::JUMP)));
        let sneak = sg_general.add(boolean("sneak", "Allows you to sneak while in GUIs.", true).on_changed(|on| release(*on, keys::SHIFT)));
        let sprint = sg_general.add(boolean("sprint", "Allows you to sprint while in GUIs.", true).on_changed(|on| release(*on, keys::SPRINT)));
        let arrows_rotate = sg_general.add(boolean("arrows-rotate", "Allows you to use your arrow keys to rotate while in GUIs.", true));
        let rotate_speed = sg_general.add(double("rotate-speed", "Rotation speed while in GUIs.", 4.0).min(0));
        Set { screens, jump, sneak, sprint, arrows_rotate, rotate_speed }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "gui-move", "Allows you to perform various actions while in GUIs."), GUIMove::new);
}

super::shared!("gui-move");

// ---- behaviour
struct GUIMove {
    s: Set,
    was_skipped: bool,
    last_frame: Option<std::time::Instant>,
}

impl GUIMove {
    fn new(settings: &Settings) -> Self {
        let s = Set::new(settings);
        share(&s);
        GUIMove { s, was_skipped: true, last_frame: None }
    }
    fn unpress(&self) {
        for k in [keys::UP, keys::DOWN, keys::LEFT, keys::RIGHT] {
            keys::set_down(k, false);
        }
        for (on, k) in [(&self.s.jump, keys::JUMP), (&self.s.sneak, keys::SHIFT), (&self.s.sprint, keys::SPRINT)] {
            if on.get() {
                keys::set_down(k, false);
            }
        }
    }
    fn check_skip(&mut self, host: &dyn ClientHost) -> bool {
        let screen = host.current_screen();
        if skip(host, screen.as_ref()) {
            if !self.was_skipped {
                self.was_skipped = true;
        self.last_frame = None;
                if screen.is_some() {
                    self.unpress();
                }
            }
            return true;
        }
        self.was_skipped = false;
        false
    }
    fn on_input(&mut self, host: &dyn ClientHost, key: &str, pressed: bool) {
        if self.check_skip(host) {
            return;
        }
        let mut pass = |k: usize| {
            if keys::matches(host, k, key) {
                keys::set_down(k, pressed);
            }
        };
        for k in [keys::UP, keys::DOWN, keys::LEFT, keys::RIGHT] {
            pass(k);
        }
        for (on, k) in [(&self.s.jump, keys::JUMP), (&self.s.sneak, keys::SHIFT), (&self.s.sprint, keys::SPRINT)] {
            if on.get() {
                pass(k);
            }
        }
    }
}

/// `onChanged` of jump, sneak and sprint.
fn release(on: bool, key: usize) {
    if !on && super::is_on("gui-move") {
        keys::set_down(key, false);
    }
}

/// `guiMove.sprint.get()`, whether the module is on or not.
pub fn sprint() -> bool {
    SET.with_borrow(|s| s.as_ref().is_some_and(|s| s.sprint.get()))
}

/// `disableSpace()`: the space bar jumps and does not press a focused button.
pub fn disable_space(host: &dyn ClientHost) -> bool {
    on().is_some_and(|s| s.jump.get()) && keys::is_default(host, keys::JUMP) && !skip(host, host.current_screen().as_ref())
}

/// `disableArrows()`: the arrow keys turn the player and do not move the focus.
pub fn disable_arrows(host: &dyn ClientHost) -> bool {
    on().is_some_and(|s| s.arrows_rotate.get()) && !skip(host, host.current_screen().as_ref())
}

/// ScreenMixin's `keyPressed`: the key goes no further than the module.
pub fn takes_key(host: &dyn ClientHost, key: &str) -> bool {
    match key.trim_start_matches("key.keyboard.") {
        "right" | "left" | "down" | "up" => disable_arrows(host),
        "space" => disable_space(host),
        _ => false,
    }
}

/// GuiMixin's `setScreen`: which of `keys::KEYS` a screen that opens does not let go.
pub fn keeps(host: &dyn ClientHost, screen: &mod_api::ScreenIdentity) -> [bool; 7] {
    let Some(s) = on().filter(|_| !skip(host, Some(screen))) else { return [false; 7] };
    [true, true, true, true, s.jump.get(), s.sneak.get(), s.sprint.get()]
}

/// `skip(Screen)`.
pub fn skip(host: &dyn ClientHost, screen: Option<&mod_api::ScreenIdentity>) -> bool {
    let (Some(screen), Some(set)) = (screen, SET.with_borrow(Clone::clone)) else { return true };
    // chat, signs, command and structure blocks are neither of the two kinds below
    let widget = crate::gui::is_open(host);
    let anvil = screen.menu.as_deref().is_some_and(|m| m.trim_start_matches("minecraft:") == "anvil");
    if !crate::gui::can_use_keys() || anvil || me().is_some_and(|me| me.typing()) {
        return true;
    }
    let container = !widget && (screen.menu.is_some() || matches!(screen.id.as_str(), "inventory" | "creative"));
    match set.screens.get() {
        Screens::GUI => !widget,
        Screens::Inventory => !container,
        Screens::Both => !(widget || container),
    }
}

impl Behaviour for GUIMove {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.was_skipped = true;
    }
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.was_skipped = true;
        self.unpress();
    }
    fn key(&mut self, _: &Module, host: &mut dyn ClientHost, event: &mod_api::InputKeyEvent<'_>) {
        match event.action {
            mod_api::KeyAction::Press => self.on_input(host, event.key, true),
            mod_api::KeyAction::Release => self.on_input(host, event.key, false),
            mod_api::KeyAction::Repeat => {
                self.check_skip(host);
            }
        }
    }
    fn mouse_button(&mut self, _: &Module, host: &mut dyn ClientHost, key: &str, pressed: bool) {
        self.on_input(host, key, pressed);
    }
    fn render_3d(&mut self, _: &Module, host: &dyn ClientHost, _: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let now = std::time::Instant::now();
        let frame_time = self.last_frame.replace(now).map_or(0.0, |t| (now - t).as_secs_f64());
        if self.check_skip(host) || !self.s.arrows_rotate.get() {
            return;
        }
        let delta = ((self.s.rotate_speed.get() * frame_time * 20.0) as f32).min(100.0);
        let down = |k: &str| if crate::utils::key_down(k) { delta } else { 0.0 };
        let yaw = down("key.keyboard.right") - down("key.keyboard.left");
        let pitch = down("key.keyboard.down") - down("key.keyboard.up");
        if super::is_on("freecam") {
            crate::modules::each_active(|m, b| {
                if m.info.name == "freecam" {
                    // `changeLookDirection`, which `turn` calls with 0.15 of its input
                    b.player_turn(m, f64::from(yaw) / 0.15, f64::from(pitch) / 0.15);
                }
            });
        } else if let Some(me) = me() {
            let p = me.body();
            me.set(motion::Set::Yaw(p.yaw + yaw));
            me.set(motion::Set::Pitch((p.pitch + pitch).clamp(-90.0, 90.0)));
        }
    }
}
