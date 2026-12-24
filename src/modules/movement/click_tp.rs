//! `systems.modules.movement.ClickTP`.
use crate::keys;
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{self, Move, Out, Set as Put};
use crate::settings::Settings;
use mod_api::{ClientHost, ClipBlock, ClipFluid, UseAnimation};

pub fn register() {
    crate::modules::add(Info::new(Category::Movement, "click-tp", "Teleports you to the block you click on."), ClickTP::new);
}

// ---- behaviour
struct ClickTP;

impl ClickTP {
    fn new(_: &Settings) -> Self {
        ClickTP
    }
}

impl Behaviour for ClickTP {
    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let Some(me) = motion::me() else { return };
        let held = crate::inv::main_hand(host);
        if held.as_ref().is_some_and(|s| s.use_animation(host) != UseAnimation::None) {
            return;
        }
        if !me.key_held(keys::USE) {
            return;
        }
        match me.crosshair() {
            Some(true) if me.interact_on() => return,
            Some(false) if held.is_some_and(|s| host.item_block(s.item()).is_some()) => return,
            _ => {}
        }
        // 210 is used here as the maximum distance for this exploit is 200 blocks. From the camera, to be
        // able to click tp while in freecam.
        let Some(camera) = host.camera() else { return };
        let from = camera.position;
        let look = motion::look(camera.yaw, camera.pitch);
        let to = std::array::from_fn(|i| from[i] + look[i] * 210.0);
        let Some(hit) = me.clip(from, to, ClipBlock::Outline, ClipFluid::None) else { return };
        if me.use_without_item(&hit) {
            return;
        }
        let pos = hit.block;
        let Some(state) = me.state(pos) else { return };
        let top = |boxes: &[[f64; 6]]| boxes.iter().map(|b| b[4]).reduce(f64::max);
        let height = top(&me.collision(pos))
            .or_else(|| host.state_outline(state).and_then(|s| top(&s)))
            .unwrap_or(1.0);
        let [x, _, z] = motion::normal(hit.face);
        let new = [f64::from(pos[0]) + 0.5 + f64::from(x), f64::from(pos[1]) + height, f64::from(pos[2]) + 0.5 + f64::from(z)];
        let at = me.body().pos;
        let distance = crate::utils::squared_distance(at, new).sqrt();
        // subtract 1 to account for the final packet with movement
        let mut required = (distance / 10.0).ceil() as i32 - 1;
        if required > 19 {
            required = 0;
        }
        for _ in 0..required {
            me.send(Out::Move(Move { pos: None, rot: None, on_ground: true, h_collision: true }));
        }
        me.send(Out::Move(Move { pos: Some(new), rot: None, on_ground: true, h_collision: true }));
        me.set(Put::Position(new));
    }
}
