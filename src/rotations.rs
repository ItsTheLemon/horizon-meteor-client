//! `utils.player.Rotations`: a priority queue of looks for the server. The first one of a tick rides on
//! the player's own movement packet, the rest get a packet each; callbacks run right after theirs, with
//! the client still turned that way. Driven by `mixin/combat/movement_pre.rs` / `movement_post.rs`.
use crate::game;
use mod_api::ClientHost;
use std::cell::RefCell;
use std::rc::Rc;

pub type Callback = Rc<dyn Fn(&mut dyn ClientHost)>;

#[derive(Clone)]
struct Rotation {
    yaw: f64,
    pitch: f64,
    priority: i32,
    client_side: bool,
    callback: Option<Callback>,
}

#[derive(Default)]
struct State {
    list: Vec<Rotation>,
    i: usize,
    last: Option<Rotation>,
    last_timer: i32,
    sent_last: bool,
    pre: [f32; 2],
    server: [f32; 2],
    timer: i32,
    rotating: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with_borrow_mut(f)
}

/// `rotate(yaw, pitch, priority, clientSide, callback)`.
pub fn rotate_with(yaw: f64, pitch: f64, priority: i32, client_side: bool, callback: Option<Callback>) {
    state(|s| {
        let i = s.list.iter().position(|r| priority > r.priority).unwrap_or(s.list.len());
        s.list.insert(i, Rotation { yaw, pitch, priority, client_side, callback });
    });
}

/// `rotate(yaw, pitch, priority, callback)`.
pub fn rotate_then(yaw: f64, pitch: f64, priority: i32, callback: impl Fn(&mut dyn ClientHost) + 'static) {
    rotate_with(yaw, pitch, priority, false, Some(Rc::new(callback)));
}

/// `rotate(yaw, pitch, priority)`; Java's default priority is 0.
pub fn rotate(yaw: f64, pitch: f64, priority: i32) {
    rotate_with(yaw, pitch, priority, false, None);
}

/// A callback into the module `name` ([`crate::module::Behaviour::rotated`] with `tag`).
pub fn call(name: &'static str, tag: i32) -> Callback {
    Rc::new(move |host: &mut dyn ClientHost| {
        if let Some(m) = crate::modules::get(name) {
            if let Ok(mut b) = m.behaviour.try_borrow_mut() {
                b.rotated(&m, host, tag);
            }
        }
    })
}

/// `serverYaw`, `serverPitch`.
pub fn server() -> [f32; 2] {
    state(|s| s.server)
}

/// `rotationTimer`: ticks since the last rotation.
pub fn timer() -> i32 {
    state(|s| s.timer)
}

pub fn rotating() -> bool {
    state(|s| s.rotating)
}

/// `setCamRotation`.
pub fn set_cam_rotation(yaw: f64, pitch: f64) {
    state(|s| {
        s.server = [yaw as f32, pitch as f32];
        s.timer = 0;
    });
}

fn set_client(yaw: f64, pitch: f64) {
    let pre = game::look();
    state(|s| s.pre = pre);
    game::set_look([yaw as f32, pitch as f32]);
}

fn reset_client() {
    game::set_look(state(|s| s.pre));
}

fn setup(r: &Rotation) {
    set_client(r.yaw, r.pitch);
    set_cam_rotation(r.yaw, r.pitch);
}

fn run(r: &Rotation, host: &mut dyn ClientHost) {
    if let Some(callback) = &r.callback {
        callback(host);
    }
}

/// `onTick` (Pre).
pub(crate) fn tick() {
    state(|s| s.timer += 1);
}

pub(crate) fn clear() {
    state(|s| *s = State::default());
}

/// `onSendMovementPacketsPre`.
pub(crate) fn movement_pre(own_camera: bool) {
    if !own_camera {
        return;
    }
    let hold = crate::systems::config::get().rotation_hold_ticks.get();
    let next = state(|s| {
        s.sent_last = false;
        if !s.list.is_empty() {
            s.rotating = true;
            (s.last, s.last_timer) = (None, 0);
            let r = s.list.get(s.i).cloned();
            s.i += 1;
            r
        } else if s.last.is_some() {
            if s.last_timer >= hold {
                (s.last, s.last_timer) = (None, 0);
                s.rotating = false;
                None
            } else {
                s.sent_last = true;
                s.last_timer += 1;
                s.last.clone()
            }
        } else {
            None
        }
    });
    if let Some(r) = next {
        setup(&r);
    }
}

/// `onSendMovementPacketsPost`.
pub(crate) fn movement_post(host: &mut dyn ClientHost, own_camera: bool) {
    if state(|s| s.list.is_empty()) {
        if state(|s| s.sent_last) {
            reset_client();
        }
        return;
    }
    // the list is read again after every callback: one may queue more
    let at = |i: usize| state(|s| s.list.get(i).cloned());
    if own_camera {
        let i = state(|s| s.i);
        if let Some(r) = i.checked_sub(1).and_then(at) {
            run(&r, host);
        }
        state(|s| {
            if s.list.len() == 1 {
                s.last = i.checked_sub(1).and_then(|i| s.list.get(i).cloned());
            }
        });
        reset_client();
    }
    while let Some(r) = at(state(|s| s.i)) {
        set_cam_rotation(r.yaw, r.pitch);
        if r.client_side {
            set_client(r.yaw, r.pitch);
        }
        game::send_move(host, None, Some([r.yaw as f32, r.pitch as f32]), None);
        run(&r, host);
        if r.client_side {
            reset_client();
        }
        state(|s| {
            if s.i + 1 == s.list.len() {
                s.last = Some(r);
            }
            s.i += 1;
        });
    }
    state(|s| {
        s.list.clear();
        s.i = 0;
    });
}
