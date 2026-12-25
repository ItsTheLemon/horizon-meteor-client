//! Handlers of another mod that hear events whether or not a module is on: what `EVENT_BUS.subscribe` of a
//! class that is no module does in Java. They run before the modules' own.
use crate::module::Frame;
use crate::motion::{Me, Move, Out};
use mod_api::ClientHost;
use std::cell::RefCell;

#[derive(Clone, Copy, Default)]
pub struct Listener {
    /// `TickEvent.Pre` / `Post`.
    pub tick_pre: Option<fn(&mut dyn ClientHost)>,
    pub tick_post: Option<fn(&mut dyn ClientHost)>,
    /// `SendMovementPacketsEvent.Pre` (true) / `Post`.
    pub send_movement: Option<fn(Me, bool)>,
    /// The packet `LocalPlayer.sendPosition` sends, and what goes in its place; `None` sends nothing.
    pub send_position: Option<fn(Me, Move) -> Option<Move>>,
    /// `PacketEvent.Sent`, also of what a module sends from inside its own events.
    pub sent: Option<fn(Me, &Out)>,
    /// `ServerboundAcceptTeleportationPacket`: the look the server has from then on.
    pub teleport_accepted: Option<fn(Me, [f32; 2])>,
    /// `ClientboundEntityEventPacket`: the entity's id and the event.
    pub entity_event: Option<fn(&mut dyn ClientHost, u32, i8)>,
    /// `BreakBlockEvent`: the player is about to break this block, also from inside a module's own events.
    pub break_block: Option<fn(&dyn ClientHost, [i32; 3])>,
    /// `Render3DEvent`, as [`crate::module::Behaviour::frame`].
    pub frame: Option<fn(&mut dyn ClientHost, Frame)>,
}

thread_local! {
    static ALL: RefCell<Vec<Listener>> = const { RefCell::new(Vec::new()) };
}

pub fn add(listener: Listener) {
    ALL.with_borrow_mut(|all| all.push(listener));
}

/// HEAD of `MultiPlayerGameMode.destroyBlock`.
pub fn breaks_block(host: &dyn ClientHost, pos: [i32; 3]) {
    all().iter().filter_map(|l| l.break_block).for_each(|f| f(host, pos));
}

pub(crate) fn all() -> Vec<Listener> {
    ALL.with_borrow(Clone::clone)
}
