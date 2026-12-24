//! `systems.modules.misc.AutoReconnect` and `mixin.DisconnectedScreenMixin`
use crate::module::{Behaviour, Category, Info};
use crate::modules;
use crate::settings::{Setting, boolean, double};
use mod_api::{ClientHost, ScreenView, ScreenWidget, Text};
use std::cell::{Cell, RefCell};

/// The buttons' ids on the game's own screen.
const RECONNECT: &str = "auto-reconnect.reconnect";
const TOGGLE: &str = "auto-reconnect.toggle";

/// `lastServerConnection`
#[derive(Clone)]
pub struct Connection {
    pub address: String,
    pub player: String,
    pub lan: bool,
    pub server_name: Option<String>,
}

struct AutoReconnect;

thread_local! {
    static SETTINGS: RefCell<Option<(Setting<f64>, Setting<bool>)>> = const { RefCell::new(None) };
    static LAST: RefCell<Option<Connection>> = const { RefCell::new(None) };
    /// The disconnected screen is open, and its countdown.
    static OPEN: Cell<bool> = const { Cell::new(false) };
    static TIME: Cell<f64> = const { Cell::new(0.0) };
    static TOGGLED: Cell<bool> = const { Cell::new(false) };
    static CONNECT: Cell<bool> = const { Cell::new(false) };
    /// The screen's size, and the x, y and width of its own last button.
    static SIZE: Cell<[f32; 2]> = const { Cell::new([0.0; 2]) };
    static BELOW: Cell<Option<[f32; 3]>> = const { Cell::new(None) };
}

pub fn register() {
    modules::add(
        Info::new(
            Category::Misc,
            "auto-reconnect",
            "Automatically reconnects when disconnected from a server.",
        ),
        |settings| {
            let sg = settings.default_group();
            let time = sg.add(
                double("delay", "The amount of seconds to wait before reconnecting to the server.", 3.5)
                    .min(0.0)
                    .decimal_places(1),
            );
            let button = sg.add(boolean(
                "hide-buttons",
                "Will hide the buttons related to Auto Reconnect.",
                false,
            ));
            SETTINGS.set(Some((time, button)));
            AutoReconnect
        },
    );
}

impl Behaviour for AutoReconnect {}

fn delay() -> f64 {
    SETTINGS.with_borrow(|s| s.as_ref().map_or(0.0, |s| s.0.get())) * 20.0
}

fn is_active() -> bool {
    modules::get("auto-reconnect").is_some_and(|m| m.active.get())
}

/// `ServerConnectBeginEvent`
pub fn connecting(connection: Connection) {
    LAST.set(Some(connection));
    // what follows it is a new disconnected screen, even within the same tick
    OPEN.set(false);
}

pub fn size() -> [f32; 2] {
    SIZE.get()
}

/// Told by `src/mixin/misc/reconnect_due.rs`.
pub fn set_below(button: Option<[f32; 3]>) {
    BELOW.set(button);
}

/// The buttons below the disconnected screen's own.
pub fn widgets(size: [f32; 2], screen: &ScreenView<'_>, widgets: &mut Vec<ScreenWidget>) {
    if screen.id != "disconnected" {
        BELOW.set(None);
        return;
    }
    SIZE.set(size);
    let hidden = SETTINGS.with_borrow(|s| s.as_ref().is_none_or(|s| s.1.get()));
    let Some([x, y, w]) = BELOW.get().filter(|_| !hidden && LAST.with_borrow(Option::is_some)) else { return };
    widgets.push(ScreenWidget::button(RECONNECT, Text::literal(text()), [x, y + 24.0, w, 20.0]));
    widgets.push(ScreenWidget::button(TOGGLE, Text::literal("Toggle Auto Reconnect"), [x, y + 48.0, w, 20.0]));
}

pub fn clicked(id: &str) {
    match id {
        RECONNECT => CONNECT.set(true),
        TOGGLE => TOGGLED.set(true),
        _ => {}
    }
}

/// `getText`
fn text() -> String {
    if is_active() {
        let time = if OPEN.get() { TIME.get() } else { delay() };
        format!("Reconnect ({})", crate::utils::fixed(time / 20.0, 1))
    } else {
        "Reconnect".to_owned()
    }
}

fn last() -> Option<Connection> {
    LAST.with_borrow(Clone::clone)
}

/// The connection the countdown asks for, once.
pub fn due() -> Option<Connection> {
    if CONNECT.take() { last() } else { None }
}

/// `DisconnectedScreen.tick`
pub fn tick(host: &mut dyn ClientHost) {
    let open = crate::screen_id(host).is_some_and(|id| id == "disconnected");
    if !OPEN.replace(open) && open {
        TIME.set(delay());
        TOGGLED.set(false);
    }
    if !open {
        return;
    }
    if TOGGLED.take()
        && let Some(m) = modules::get("auto-reconnect")
    {
        modules::toggle(&m, host);
        TIME.set(delay());
    }
    if !is_active() || LAST.with_borrow(Option::is_none) {
        return;
    }
    if TIME.get() <= 0.0 {
        CONNECT.set(true);
    } else {
        TIME.set(TIME.get() - 1.0);
    }
}
