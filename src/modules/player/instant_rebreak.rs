//! `systems.modules.player.InstantRebreak`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, ShapeMode, rgba};
use crate::settings::{Setting, Settings, boolean, color, int};
use crate::{game, interact, inv, rotations};
use mod_api::ClientHost;

struct InstantRebreak {
    tick_delay: Setting<i32>,
    pick: Setting<bool>,
    rotate: Setting<bool>,
    render: Setting<bool>,
    shape_mode: Setting<ShapeMode>,
    side_color: Setting<Color>,
    line_color: Setting<Color>,
    pos: [i32; 3],
    ticks: i32,
    direction: Option<[i32; 3]>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "instant-rebreak", "Instantly re-breaks blocks in the same position."),
        |settings: &Settings| {
            let general = settings.default_group();
            let render = settings.group("Render");
            let module = InstantRebreak {
                tick_delay: general.add(int("delay", "The delay between break attempts.", 0).min(0).slider_max(20)),
                pick: general.add(boolean("only-pick", "Only tries to mine the block if you are holding a pickaxe.", true)),
                rotate: general.add(boolean("rotate", "Faces the block being mined server side.", true)),
                render: render.add(boolean("render", "Renders an overlay on the block being broken.", true)),
                shape_mode: render.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both)),
                side_color: render.add(color(
                    "side-color",
                    "The color of the sides of the blocks being rendered.",
                    rgba(204, 0, 0, 10),
                )),
                line_color: render.add(color(
                    "line-color",
                    "The color of the lines of the blocks being rendered.",
                    rgba(204, 0, 0, 255),
                )),
                pos: [0, i32::MIN, 0],
                ticks: 0,
                direction: None,
            };
            PICK.set(Some(module.pick.clone()));
            module
        },
    );
}

thread_local! {
    /// `blockPos`, `direction` and the `only-pick` setting, for [`breaks`].
    static BLOCK: std::cell::Cell<([i32; 3], Option<[i32; 3]>)> = const { std::cell::Cell::new(([0, i32::MIN, 0], None)) };
    static PICK: std::cell::RefCell<Option<Setting<bool>>> = const { std::cell::RefCell::new(None) };
}

/// The start of `BlockUtils.breakBlock`: the block this module watches only gets its packet.
pub fn breaks(host: &dyn ClientHost, pos: [i32; 3]) -> bool {
    let (at, direction) = BLOCK.get();
    if at != pos || !crate::modules::is_active("instant-rebreak") {
        return false;
    }
    let pick = PICK.with_borrow(|p| p.as_ref().is_some_and(Setting::get));
    if !mines(host, at, pick) {
        return false;
    }
    interact::destroy_action(at, direction.unwrap_or([0, 1, 0]), 3);
    true
}

/// `shouldMine()`. Outside the build height `canBreak` sees void air, which has no outline.
fn mines(host: &dyn ClientHost, pos: [i32; 3], pick: bool) -> bool {
    pos[1] != i32::MIN
        && interact::can_break(host, pos)
        && (!pick || inv::in_tag(host, inv::main_hand(host).as_ref(), "minecraft:pickaxes"))
}

impl InstantRebreak {
    fn should_mine(&self, host: &dyn ClientHost) -> bool {
        mines(host, self.pos, self.pick.get())
    }
}

impl Behaviour for InstantRebreak {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.ticks = 0;
        self.pos = [0, -1, 0];
        BLOCK.set((self.pos, self.direction));
    }

    fn start_breaking(&mut self, _: &Module, pos: [i32; 3], face: [i32; 3], _: bool) -> bool {
        self.direction = Some(face);
        self.pos = pos;
        BLOCK.set((pos, self.direction));
        false
    }

    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if self.ticks >= self.tick_delay.get() {
            self.ticks = 0;
            if self.should_mine(&*host) {
                if self.rotate.get() {
                    if let Some((yaw, pitch)) = interact::angles_to(&*host, self.pos) {
                        rotations::rotate_with(yaw, pitch, 0, false, Some(rotations::call("instant-rebreak", 0)));
                    }
                } else {
                    self.send_packet();
                }
                game::send_punch();
            }
        } else {
            self.ticks += 1;
        }
    }

    fn rotated(&mut self, _: &Module, _: &mut dyn ClientHost, _: i32) {
        self.send_packet();
    }

    fn render_3d(&mut self, _: &Module, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        if !self.render.get() || !self.should_mine(host) {
            return;
        }
        let mut r = Renderer3D::default();
        r.block(self.pos, self.side_color.get(), self.line_color.get(), self.shape_mode.get(), 0);
        r.flush(&mut *event.draw);
    }
}

impl InstantRebreak {
    fn send_packet(&self) {
        interact::destroy_action(self.pos, self.direction.unwrap_or([0, 1, 0]), 3);
    }
}
