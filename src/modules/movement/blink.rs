//! `systems.modules.movement.Blink`.
use crate::fakes::{self, Fake};
use crate::module::{Behaviour, Category, Info, Module};
use crate::motion::{self, Move, Out, Set as Put};
use crate::settings::{Keybind, Setting, Settings, boolean, int, keybind};
use mod_api::ClientHost;
use std::cell::Cell;
use std::rc::Rc;

struct Set {
    render_original: Setting<bool>,
    delay: Setting<i32>,
    #[allow(dead_code)]
    cancel_blink: Setting<Keybind>,
}

impl Set {
    fn new(settings: &Settings, cancelled: Rc<Cell<bool>>) -> Self {
        let sg_general = settings.default_group();
        let render_original = sg_general.add(boolean("render-original", "Renders your player model at the original position.", true));
        let delay = sg_general.add(int("pulse-delay", "After the duration in ticks has elapsed, send all packets and start blinking again. 0 to disable.", 0).min(0).slider_max(60));
        let cancel_blink = sg_general.add(keybind("cancel-blink", "Cancels sending packets and sends you back to your original position.", Keybind::none()).action(move || {
            cancelled.set(true);
            if let Some(m) = crate::modules::get("blink").filter(|m| m.is_active()) {
                m.queue_toggle();
            }
        }));
        Set { render_original, delay, cancel_blink }
    }
}

pub fn register() {
    let mut info = Info::new(Category::Movement, "blink", "Allows you to essentially teleport while suspending motion updates.");
    info.run_in_main_menu = true;
    crate::modules::add(info, Blink::new);
}

// ---- behaviour
struct Blink {
    s: Set,
    packets: Vec<Move>,
    model: Option<u32>,
    start: [f64; 3],
    cancelled: Rc<Cell<bool>>,
    sending: bool,
    timer: i32,
}

impl Blink {
    fn new(settings: &Settings) -> Self {
        let cancelled = Rc::new(Cell::new(false));
        let s = Set::new(settings, cancelled.clone());
        Blink { s, packets: Vec::new(), model: None, start: [0.0; 3], cancelled, sending: false, timer: 0 }
    }
    fn start(&mut self) {
        let Some(me) = motion::me() else { return };
        if self.s.render_original.get() {
            let host = me.host();
            let name = crate::utils::me(host).map(|e| crate::utils::entity_name(host, e)).unwrap_or_default();
            let like = Fake { id: 0, do_not_push: true, hide_when_inside_camera: true, no_hit: true };
            self.model = fakes::spawn(&name, 20.0, true, like);
        }
        self.start = me.body().pos;
    }
    fn stop(&mut self) {
        let Some(me) = motion::me() else { return };
        self.dump(!self.cancelled.get());
        if self.cancelled.get() {
            me.set(Put::Position(self.start));
            me.set(Put::Velocity([0.0; 3]));
        }
        self.cancelled.set(false);
    }
    fn dump(&mut self, send: bool) {
        self.sending = true;
        let packets = std::mem::take(&mut self.packets);
        if let (true, Some(me)) = (send, motion::me()) {
            for p in packets {
                me.send(Out::Move(p));
            }
        }
        self.sending = false;
        if let Some(id) = self.model.take() {
            fakes::despawn(id);
        }
        self.timer = 0;
    }
}

impl Behaviour for Blink {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.start();
    }
    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.stop();
    }
    fn tick_post(&mut self, _: &Module, _: &mut dyn ClientHost) {
        if motion::me().is_none() {
            return;
        }
        self.timer += 1;
        let delay = self.s.delay.get();
        if delay != 0 && delay <= self.timer {
            self.stop();
            self.start();
        }
    }
    fn packet_sending(&mut self, _: &Module, _: motion::Me, packet: &mut Out) -> bool {
        let Out::Move(p) = packet else { return true };
        if self.sending {
            return true;
        }
        // the Java compares what the packet carries (-1 where it does not), and never the collision flag
        let same = |a: &Move, b: &Move| {
            let (pos, rot) = (|m: &Move| m.pos.unwrap_or([-1.0; 3]), |m: &Move| m.rot.unwrap_or([-1.0; 2]));
            a.on_ground == b.on_ground && rot(a) == rot(b) && pos(a) == pos(b)
        };
        if !self.packets.last().is_some_and(|prev| same(prev, p)) {
            self.packets.push(*p);
        }
        false
    }
    fn game_joined(&mut self, m: &Module, host: &mut dyn ClientHost) {
        m.warning(host, "Blink is currently enabled; you won't be able to interact with anything properly until you disable it!");
    }
    fn game_left(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.dump(false);
        self.cancelled.set(false);
    }
    fn info_string(&self) -> Option<String> {
        Some(crate::utils::fixed(f64::from(self.timer as f32 / 20.0), 1))
    }
}
