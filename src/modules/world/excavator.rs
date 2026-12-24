//! `systems.modules.world.Excavator`. Registered only where Baritone is installed, as Java's needs it.
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Renderer3D, ShapeMode};
use crate::settings::{Keybind, Setting, SettingColor, Settings, boolean, color, keybind};
use baritone::api;
use mod_api::{ClientHost, CrosshairTarget, KeyAction};

#[derive(Clone, Copy, PartialEq)]
enum Status {
    SelStart,
    SelEnd,
    Working,
}

struct Excavator {
    selection_bind: Setting<Keybind>,
    log_selection: Setting<bool>,
    keep_active: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    side_color: Setting<SettingColor>,
    line_color: Setting<SettingColor>,
    status: Status,
    start: [i32; 3],
}

pub fn register() {
    crate::modules::add(Info::new(Category::World, "excavator", "Excavate a selection area."), Excavator::new);
}

/// `mc.hitResult instanceof BlockHitResult`.
fn looked_at(host: &dyn ClientHost) -> Option<[i32; 3]> {
    match host.crosshair_target() {
        Some(CrosshairTarget::Block { pos, .. }) => Some([pos.x, pos.y, pos.z]),
        _ => None,
    }
}

impl Excavator {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let r = settings.group("Rendering");
        Excavator {
            selection_bind: g.add(keybind("selection-bind", "Bind to draw selection.", Keybind::key("key.mouse.right"))),
            log_selection: g.add(boolean("log-selection", "Logs the selection coordinates to the chat.", true)),
            keep_active: g.add(boolean("keep-active", "Keep the module active after finishing the excavation.", false)),
            shape_mode: r.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both)),
            side_color: r.add(color("side-color", "The side color.", SettingColor::rgba(255, 255, 255, 50))),
            line_color: r.add(color("line-color", "The line color.", SettingColor::rgba(255, 255, 255, 255))),
            status: Status::SelStart,
            start: [0; 3],
        }
    }

    fn pressed(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if self.selection_bind.get().is_pressed() && host.current_screen().is_none() {
            self.select_corners(m, host);
        }
    }

    fn select_corners(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let Some(pos) = looked_at(host) else { return };
        let [x, y, z] = pos;
        match self.status {
            Status::SelStart => {
                self.start = pos;
                self.status = Status::SelEnd;
                if self.log_selection.get() {
                    m.info(host, &format!("Start corner set: ({x}, {y}, {z})"));
                }
            }
            Status::SelEnd => {
                self.status = Status::Working;
                if self.log_selection.get() {
                    m.info(host, &format!("End corner set: ({x}, {y}, {z})"));
                }
                api::add_selection(host, self.start, pos);
                api::clear_area(host, self.start, pos);
            }
            Status::Working => {}
        }
    }
}

impl Behaviour for Excavator {
    fn on_deactivate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        api::remove_last_selection(host);
        if api::is_building(host) {
            api::stop(host);
        }
        self.status = Status::SelStart;
    }

    fn mouse_button(&mut self, m: &Module, host: &mut dyn ClientHost, _: &str, pressed: bool) {
        if pressed {
            self.pressed(m, host);
        }
    }

    fn key(&mut self, m: &Module, host: &mut dyn ClientHost, event: &mod_api::InputKeyEvent<'_>) {
        if event.action == KeyAction::Press {
            self.pressed(m, host);
        }
    }

    fn render_3d(&mut self, m: &Module, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        if self.status != Status::Working {
            let Some(pos) = looked_at(host) else { return };
            let mut r = Renderer3D::default();
            r.block(pos, self.side_color.get().into(), self.line_color.get().into(), self.shape_mode.get(), 0);
            r.flush(&mut *event.draw);
        } else if !api::is_building(host) {
            if self.keep_active.get() {
                api::remove_last_selection(host);
                self.status = Status::SelStart;
            } else if m.is_active() {
                m.queue_toggle();
            }
        }
    }
}
