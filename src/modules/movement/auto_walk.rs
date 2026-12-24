//! `systems.modules.movement.AutoWalk`.
use crate::pathing;
use crate::keys;
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{Me, PlayerMove, body};
use crate::settings::{Setting, Settings, boolean};
use mod_api::ClientHost;
use super::guimove;

crate::meteor_enum!(
    pub enum Mode { Simple => "Simple", Smart => "Smart" }
);
crate::meteor_enum!(
    pub enum Direction { Forwards => "Forwards", Backwards => "Backwards", Left => "Left", Right => "Right" }
);

#[derive(Clone)]
struct Set {
    mode: Setting<Mode>,
    direction: Setting<Direction>,
    disable_on_input: Setting<bool>,
    disable_on_y: Setting<bool>,
    wait_for_chunks: Setting<bool>,
}

impl Set {
    fn new(settings: &Settings) -> Self {
        let sg_general = settings.default_group();
        let mode = sg_general.add(Mode::setting("mode", "Walking mode.", Mode::Smart).on_changed(|mode| mode_changed(*mode)));
        let direction = sg_general.add(Direction::setting("simple-direction", "The direction to walk in simple mode.", Direction::Forwards).visible({ let mode = mode.clone(); move || mode.get() == Mode::Simple }).on_changed(|_| unpress_if_on()));
        let disable_on_input = sg_general.add(boolean("disable-on-input", "Disable module on manual movement input", false));
        let disable_on_y = sg_general.add(boolean("disable-on-y-change", "Disable module if player moves vertically", false).visible({ let mode = mode.clone(); move || mode.get() == Mode::Simple }));
        let wait_for_chunks = sg_general.add(boolean("no-unloaded-chunks", "Do not allow movement into unloaded chunks", true).visible({ let mode = mode.clone(); move || mode.get() == Mode::Simple }));
        Set { mode, direction, disable_on_input, disable_on_y, wait_for_chunks }
    }
}

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "auto-walk", "Automatically walks forward."), AutoWalk::new);
}

super::shared!("auto-walk");

// ---- behaviour
struct AutoWalk {
    s: Set,
}

impl AutoWalk {
    fn new(settings: &Settings) -> Self {
        let s = Set::new(settings);
        share(&s);
        AutoWalk { s }
    }
    fn on_movement(&self, m: &Module, host: &dyn ClientHost) {
        if !self.s.disable_on_input.get() {
            return;
        }
        if let Some(screen) = host.current_screen() {
            if !super::is_on("gui-move") || guimove::skip(host, Some(&screen)) {
                return;
            }
        }
        m.queue_toggle();
    }
}

/// `onChanged` of the mode.
fn mode_changed(mode: Mode) {
    if super::is_on("auto-walk") && body().is_some() {
        crate::gui::later_quietly(move |host| if mode == Mode::Simple { pathing::stop(host) } else { create_goal(host) });
        unpress();
    }
}

fn create_goal(host: &dyn ClientHost) {
    if let Some(p) = body() {
        pathing::move_in_direction(host, p.yaw);
    }
}

/// `onChanged` of the direction.
fn unpress_if_on() {
    if super::is_on("auto-walk") {
        unpress();
    }
}

fn unpress() {
    for k in [keys::UP, keys::DOWN, keys::LEFT, keys::RIGHT] {
        keys::set_down(k, false);
    }
}

fn is_movement_key(host: &dyn ClientHost, key: &str) -> bool {
    [keys::UP, keys::DOWN, keys::LEFT, keys::RIGHT, keys::SHIFT, keys::JUMP].iter().any(|&k| keys::matches(host, k, key))
}

impl Behaviour for AutoWalk {
    fn on_activate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if self.s.mode.get() == Mode::Smart {
            create_goal(host);
        }
    }
    fn on_deactivate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if self.s.mode.get() == Mode::Simple {
            unpress();
        } else {
            pathing::stop(host);
        }
    }
    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if self.s.mode.get() == Mode::Simple {
            let Some(p) = body() else { return };
            if self.s.disable_on_y.get() && p.old_pos[1] != p.pos[1] {
                m.queue_toggle();
                return;
            }
            keys::set_down(
                match self.s.direction.get() {
                    Direction::Forwards => keys::UP,
                    Direction::Backwards => keys::DOWN,
                    Direction::Left => keys::LEFT,
                    Direction::Right => keys::RIGHT,
                },
                true,
            );
        } else if !pathing::AVAILABLE {
            m.info(host, "Smart mode requires Baritone");
            m.queue_toggle();
        }
    }
    fn key(&mut self, m: &Module, host: &mut dyn ClientHost, event: &mod_api::InputKeyEvent<'_>) {
        if event.action == mod_api::KeyAction::Press && is_movement_key(host, event.key) {
            self.on_movement(m, host);
        }
    }
    fn mouse_button(&mut self, m: &Module, host: &mut dyn ClientHost, key: &str, pressed: bool) {
        if pressed && is_movement_key(host, key) {
            self.on_movement(m, host);
        }
    }
    fn player_move(&mut self, _: &Module, me: Me, e: &mut PlayerMove) {
        if self.s.mode.get() == Mode::Simple && self.s.wait_for_chunks.get() {
            let p = me.body().pos;
            let chunk_x = ((p[0] + e.movement[0] * 2.0) / 16.0) as i32;
            let chunk_z = ((p[2] + e.movement[2] * 2.0) / 16.0) as i32;
            if !me.has_chunk(chunk_x, chunk_z) {
                e.set_xz(me, 0.0, 0.0);
            }
        }
    }
}
