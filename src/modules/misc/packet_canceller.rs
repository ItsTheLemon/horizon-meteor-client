//! `systems.modules.misc.PacketCanceller`. The game answers keep-alives, cookies and the packets of the
//! configuration phase on the connection's own thread, where a mod does not see them.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, list};

struct PacketCanceller {
    s2c_packets: Setting<Vec<String>>,
    c2s_packets: Setting<Vec<String>>,
}

pub fn register() {
    let mut info = Info::new(Category::Misc, "packet-canceller", "Allows you to cancel certain packets. [Keep-alive, cookie and configuration packets are not available on official Horizon]");
    info.run_in_main_menu = true;
    crate::modules::add(info, |settings| {
        let sg = settings.default_group();
        PacketCanceller {
            s2c_packets: sg.add(list(ListOf::ClientPacket, "S2C-packets", "Server-to-client packets to cancel.", &[])),
            c2s_packets: sg.add(list(ListOf::ServerPacket, "C2S-packets", "Client-to-server packets to cancel.", &[])),
        }
    });
}

pub(super) fn has(packets: &Setting<Vec<String>>, name: &str) -> bool {
    packets.with(|p| p.iter().any(|x| x == name))
}

impl Behaviour for PacketCanceller {
    fn packet_arrives(&mut self, _: &Module, name: &str, _: &dyn Fn() -> String) -> bool {
        has(&self.s2c_packets, name)
    }
    fn packet_leaves(&mut self, _: &Module, name: &str, _: &dyn Fn() -> String) -> bool {
        has(&self.c2s_packets, name)
    }
}
