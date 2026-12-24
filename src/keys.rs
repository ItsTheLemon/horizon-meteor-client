//! `KeyMapping.isDown` / `setDown` of the movement keys. Horizon reads its keyboard anew each tick, so
//! what a module set is kept here until the key itself moves, or a screen opens or closes
//! (`KeyMapping.releaseAll` / `setAll`).
use std::cell::Cell;

pub const UP: usize = 0;
pub const DOWN: usize = 1;
pub const LEFT: usize = 2;
pub const RIGHT: usize = 3;
pub const JUMP: usize = 4;
pub const SHIFT: usize = 5;
pub const SPRINT: usize = 6;
/// Horizon's names of them, as `host.key_binding_state` and the options file have them.
pub const KEYS: [&str; 7] =
    ["key.forward", "key.back", "key.left", "key.right", "key.jump", "key.sneak", "key.sprint"];

thread_local! {
    static SET: Cell<[Option<bool>; 7]> = const { Cell::new([None; 7]) };
    /// `input.keyPresses.shift()` of the last tick.
    static SHIFT_INPUT: Cell<bool> = const { Cell::new(false) };
    static PRESSED: Cell<[bool; 4]> = const { Cell::new([false; 4]) };
    static FORCED: Cell<bool> = const { Cell::new(false) };
    static HELD: Cell<[bool; 7]> = const { Cell::new([false; 7]) };
    /// The screen the keys were last read under.
    static SCREEN: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// `input.keyPresses`: forward, backward, left and right of the last tick.
/// `keyUse`: read only, `key_held` takes it.
pub const USE: usize = 7;

pub fn pressed() -> [bool; 4] {
    PRESSED.get()
}

/// `key.setDown(down)`.
pub fn set_down(key: usize, down: bool) {
    let mut s = SET.get();
    s[key] = Some(down);
    SET.set(s);
}

/// `key.matches(event)`: whether the key or button that moved is this mapping's.
pub fn matches(host: &dyn mod_api::ClientHost, key: usize, name: &str) -> bool {
    host.all_keybinds().iter().any(|b| b.owner.is_empty() && b.id == KEYS[key] && b.key == name)
}

/// `key.isDefault()`.
pub fn is_default(host: &dyn mod_api::ClientHost, key: usize) -> bool {
    host.all_keybinds().iter().any(|b| b.owner.is_empty() && b.id == KEYS[key] && b.key == b.default_key)
}

/// `Input.isPressed(key)`: the key or button itself, also behind a screen.
pub fn is_pressed(host: &dyn mod_api::ClientHost, key: usize) -> bool {
    host.all_keybinds().iter().any(|b| b.owner.is_empty() && b.id == KEYS[key] && crate::utils::key_down(&b.key))
}

/// `key.isDown()`.
pub fn is_down(key: usize) -> bool {
    match SET.get()[key] {
        Some(down) => down,
        None => crate::motion::me().is_some_and(|me| me.key_held(key)),
    }
}

/// Before the keys are read: a key the player moved since is the player's again.
pub fn refresh() {
    let Some(me) = crate::motion::me() else { return };
    screen_changed(me.host());
    let (mut held, mut set) = (HELD.get(), SET.get());
    for k in 0..7 {
        let now = me.key_held(k);
        if now != held[k] {
            set[k] = None;
        }
        held[k] = now;
    }
    HELD.set(held);
    SET.set(set);
}

/// `KeyMapping.releaseAll()` once a screen opened or closed; as GuiMixin's `setScreen`, the keys GUIMove
/// moves the player with stay as they were.
pub fn screen_changed(host: &dyn mod_api::ClientHost) {
    let screen = host.current_screen();
    let id = screen.as_ref().map(|s| s.id.to_string());
    if SCREEN.with_borrow(|s| *s == id) {
        return;
    }
    SCREEN.set(id);
    let keep = screen.as_ref().map_or([false; 7], |s| crate::modules::movement::guimove::keeps(host, s));
    let (held, set) = (HELD.get(), SET.get());
    SET.set(std::array::from_fn(|k| keep[k].then(|| set[k].unwrap_or(held[k]))));
    // read anew, so that the key the screen now hides does not count as one let go
    HELD.set(std::array::from_fn(|k| crate::motion::me().is_some_and(|me| me.key_held(k))));
}

/// `input.keyPresses` with shift down, until the keys are read again.
pub fn press_shift() {
    FORCED.set(true);
    SHIFT_INPUT.set(true);
    if let Some(me) = crate::motion::me() {
        me.set(crate::motion::Set::Shift(true));
    }
}
pub fn shift_forced() -> bool {
    FORCED.get()
}

/// `KeyboardInput.tick`: the keys the player moves by this tick (`KEYS`' order), then Meteor's
/// mixins on it.
pub fn input(host: &dyn mod_api::ClientHost, keys: &mut [bool; 7]) {
    refresh();
    FORCED.set(false);
    for (k, down) in keys.iter_mut().enumerate() {
        *down = SET.get()[k].unwrap_or(*down);
    }
    let axis = |a: bool, b: bool| f32::from(u8::from(a)) - f32::from(u8::from(b));
    let mut e = mod_api::MovementInputEvent {
        forward: axis(keys[UP], keys[DOWN]),
        strafe: axis(keys[LEFT], keys[RIGHT]),
        jump: keys[JUMP],
        sneak: keys[SHIFT],
        forward_key: keys[UP],
        backward_key: keys[DOWN],
        left_key: keys[LEFT],
        right_key: keys[RIGHT],
        sprint: keys[SPRINT],
    };
    crate::modules::each_active(|m, b| b.movement_input(m, host, &mut e));
    SHIFT_INPUT.set(e.sneak);
    PRESSED.set([e.forward_key, e.backward_key, e.left_key, e.right_key]);
    *keys = [e.forward_key, e.backward_key, e.left_key, e.right_key, e.jump, e.sneak, e.sprint];
}

/// `input.keyPresses.shift()`.
pub fn shift_input() -> bool {
    SHIFT_INPUT.get()
}

/// `LocalPlayer.isShiftKeyDown` with LocalPlayerMixin's; `sent` is what the server was told.
pub fn shift_down(sent: bool) -> bool {
    if crate::motion::no_shift() {
        return false;
    }
    if crate::motion::send_sneaking() || FORCED.get() { SHIFT_INPUT.get() } else { sent }
}
