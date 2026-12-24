//! `systems.modules.misc.AntiPacketKick`. The game itself drops a packet it cannot read and goes on, as
//! `catch-exceptions` asks; its size limits belong to the connection and stay.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean};
use mod_api::ClientHost;
use std::cell::{OnceCell, RefCell};

thread_local! {
    static OPTIONS: OnceCell<(Setting<bool>, Setting<bool>)> = const { OnceCell::new() };
    /// Errors for the chat.
    static CAUGHT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

struct AntiPacketKick;

pub fn register() {
    crate::modules::add(
        Info::new(
            Category::Misc,
            "anti-packet-kick",
            "Attempts to prevent you from being disconnected by large packets. [Lifting the packet size limits is not available on official Horizon]",
        ),
        |settings: &Settings| {
            let g = settings.default_group();
            let catch = g.add(boolean("catch-exceptions", "Drops corrupted packets. Horizon always does this; the option only decides whether they can be logged.", false));
            let shown = catch.clone();
            let log = g.add(boolean("log-exceptions", "Logs caught exceptions.", true).visible(move || shown.get()));
            OPTIONS.with(|o| o.set((catch, log)).ok());
            AntiPacketKick
        },
    );
}

/// Whether errors in packets are logged.
pub fn logs() -> bool {
    crate::modules::is_active("anti-packet-kick") && OPTIONS.with(|o| o.get().is_some_and(|(c, l)| c.get() && l.get()))
}

/// `exceptionCaught`
pub fn caught(error: &str) {
    if logs() {
        CAUGHT.with_borrow_mut(|c| c.push(error.to_owned()));
    }
}

impl Behaviour for AntiPacketKick {
    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        for error in CAUGHT.take() {
            m.warning(host, &format!("Caught exception: {error}"));
        }
    }
}
