//! `systems.modules.world.AutoSign`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, int};
use mod_api::{ClientHost, Identifier, ServerboundPlayPacket};
use std::collections::VecDeque;

struct AutoSign {
    delay: Setting<i32>,
    /// The lines and side of the last sign written.
    text: Option<([String; 4], bool)>,
    queue: VecDeque<Vec<u8>>,
    timer: i32,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::World, "auto-sign", "Automatically writes signs. The first sign's text will be used."),
        AutoSign::new,
    );
}

impl AutoSign {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        AutoSign {
            delay: g.add(int("delay", "The tick delay between sign update packets.", 10).range(0, 100).slider(0, 100)),
            text: None,
            queue: VecDeque::new(),
            timer: 0,
        }
    }
}

/// `ServerboundSignUpdatePacket`: position, four lines, the side.
pub fn sign_update(pos: [i32; 3], lines: &[String; 4], front: bool) -> Vec<u8> {
    let packed = ((i64::from(pos[0]) & 0x3FF_FFFF) << 38) | ((i64::from(pos[2]) & 0x3FF_FFFF) << 12) | (i64::from(pos[1]) & 0xFFF);
    let mut body = packed.to_be_bytes().to_vec();
    for line in lines {
        let mut n = line.len();
        while n >= 0x80 {
            body.push((n & 0x7F) as u8 | 0x80);
            n >>= 7;
        }
        body.push(n as u8);
        body.extend_from_slice(line.as_bytes());
    }
    body.push(u8::from(front));
    body
}

impl Behaviour for AutoSign {
    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.text = None;
    }

    fn sign_sent(&mut self, _m: &Module, lines: [String; 4], front: bool) {
        self.text = Some((lines, front));
    }

    fn sign_opening(&mut self, _m: &Module, pos: [i32; 3]) -> bool {
        let Some((lines, front)) = &self.text else { return false };
        self.queue.push_back(sign_update(pos, lines, *front));
        true
    }

    fn tick_post(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        if self.queue.is_empty() {
            self.timer = 0;
            return;
        }
        if self.timer < self.delay.get() {
            self.timer += 1;
            return;
        }
        if let (Some(body), Ok(id)) = (self.queue.pop_front(), Identifier::parse("minecraft:sign_update")) {
            let _ = host.send_packet(ServerboundPlayPacket::new(id, body));
        }
        self.timer = 0;
    }
}
