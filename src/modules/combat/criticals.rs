//! `systems.modules.combat.Criticals`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, double};
use crate::{game, inv, mobs, player, utils};
use mod_api::{ClientHost, Flow};
use std::cell::Cell;

crate::meteor_enum! {
    pub enum Mode {
        None => "None", Packet => "Packet", UpdatedNCP => "UpdatedNCP", OldNCP => "OldNCP", Jump => "Jump",
        MiniJump => "MiniJump"
    }
}

thread_local! {
    static SENDING: Cell<bool> = const { Cell::new(false) };
}

/// Whether the movement packet on its way out is one of these: Java tags it 1337, and NoFall leaves it alone.
pub fn sending() -> bool {
    SENDING.get()
}

struct Criticals {
    mode: Setting<Mode>,
    ka: Setting<bool>,
    mace: Setting<bool>,
    extra_height: Setting<f64>,
    attack_packet: Option<u32>,
    swing_packet: bool,
    send_packets: bool,
    send_timer: i32,
    last_y: f64,
    waiting_for_peak: bool,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "criticals", "Performs critical attacks when you hit your target."),
        Criticals::new,
    );
}

impl Criticals {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let m = settings.group("Mace");
        let mode = g.add(Mode::setting("mode", "The mode on how Criticals will function.", Mode::Packet));
        let shown = mode.clone();
        let ka = g.add(
            boolean("only-killaura", "Only performs crits when using killaura.", false)
                .visible(move || shown.get() != Mode::None),
        );
        let mace = m.add(boolean("smash-attack", "Will always perform smash attacks when using a mace.", true));
        let shown = mace.clone();
        let extra_height = m.add(
            double(
                "additional-height",
                "The amount of additional height to spoof. More height means more damage.",
                0.0,
            )
            .min(0)
            .slider(0, 100)
            .visible(move || shown.get()),
        );
        Criticals {
            mode,
            ka,
            mace,
            extra_height,
            attack_packet: None,
            swing_packet: false,
            send_packets: false,
            send_timer: 0,
            last_y: 0.0,
            waiting_for_peak: false,
        }
    }

    fn skip_crit(&self, host: &dyn ClientHost) -> bool {
        let Some(me) = utils::me(host) else { return true };
        if matches!(self.mode.get(), Mode::Jump | Mode::MiniJump) && player::is_in_cobweb(host, me) {
            return true;
        }
        !player::on_ground(host)
            || me.is_in_water(host).unwrap_or(false)
            || me.is_in_lava(host).unwrap_or(false)
            || host.living(me).and_then(|l| l.is_climbing(host)).unwrap_or(false)
    }

    /// `onSendPacket` of an attack; true cancels the packet.
    fn on_attack(&mut self, host: &mut dyn ClientHost, id: u32) -> bool {
        if self.mace.get() && inv::is(host, inv::main_hand(host).as_ref(), "minecraft:mace") {
            if host.local_is_fall_flying() {
                return false;
            }
            send(host, 0.0);
            send(host, 1.501 + self.extra_height.get());
            send(host, 0.0);
            return false;
        }
        if self.skip_crit(host) {
            return false;
        }
        let Some(entity) = utils::entities(host).into_iter().find(|e| e.id() == id) else { return false };
        if !mobs::is_living(host, entity) || (self.ka.get() && super::kill_aura::target() != Some(entity)) {
            return false;
        }
        match self.mode.get() {
            Mode::None => {}
            Mode::Packet => {
                send(host, 0.0625);
                send(host, 0.0);
            }
            Mode::UpdatedNCP => {
                send(host, 0.0000008);
                send(host, 0.0);
            }
            Mode::OldNCP => {
                send(host, 0.11);
                send(host, 0.1100013579);
                send(host, 0.0000013579);
            }
            mode @ (Mode::Jump | Mode::MiniJump) => {
                if !self.send_packets {
                    self.send_packets = true;
                    self.attack_packet = Some(id);
                    if mode == Mode::Jump {
                        game::jump();
                        self.waiting_for_peak = true;
                        self.last_y = player::position(host)[1];
                    } else {
                        if let Some([x, _, z]) = utils::me(host).and_then(|e| e.velocity(host)) {
                            host.set_local_player_velocity([x, 0.25, z]);
                        }
                        self.send_timer = 4;
                    }
                    return true;
                }
            }
        }
        false
    }
}

fn send(host: &dyn ClientHost, height: f64) {
    let [x, y, z] = player::position(host);
    SENDING.set(true);
    game::send_move(host, Some([x, y + height, z]), None, Some(false));
    SENDING.set(false);
}

impl Behaviour for Criticals {
    fn on_activate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        self.attack_packet = None;
        self.swing_packet = false;
        self.send_packets = false;
        self.send_timer = 0;
        self.last_y = 0.0;
        self.waiting_for_peak = false;
    }

    fn attack_packet(&mut self, _m: &Module, host: &mut dyn ClientHost, id: u32) -> bool {
        self.on_attack(host, id)
    }

    fn packet_send(&mut self, _m: &Module, host: &dyn ClientHost, event: &mut mod_api::ClientPacketSendEvent<'_>) -> Flow {
        if event.packet.id.to_string() == "minecraft:punch"
            && self.mode.get() != Mode::Packet
            && !self.skip_crit(host)
            && self.send_packets
            && !self.swing_packet
        {
            self.swing_packet = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn tick_pre(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        if !self.send_packets {
            return;
        }
        if self.mode.get() == Mode::Jump && self.waiting_for_peak {
            let y = player::position(host)[1];
            if y <= self.last_y {
                self.waiting_for_peak = false;
                self.send_timer = 0; // attack on the next tick after the peak
            }
            self.last_y = y;
            return;
        }
        if self.send_timer > 0 {
            self.send_timer -= 1;
            return;
        }
        let (Some(id), true) = (self.attack_packet, self.swing_packet) else {
            self.send_packets = false;
            return;
        };
        // the packet passes Java's own handler again: with a mace that makes it a smash attack
        if !self.on_attack(host, id) {
            game::send_attack(id);
        }
        game::send_punch();
        self.attack_packet = None;
        self.swing_packet = false;
        self.send_packets = false;
    }

    fn info_string(&self) -> Option<String> {
        Some(self.mode.get().text().to_owned())
    }
}
