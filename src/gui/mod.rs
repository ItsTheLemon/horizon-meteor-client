//! `gui.WidgetScreen` over a Horizon mod screen: the stack of screens, the input hooks and the key
//! that opens the GUI.
pub mod books;
pub mod containers;
pub mod controls;
pub mod data;
pub mod font;
pub mod nametag;
pub mod hud_screens;
pub mod notebot_screen;
pub mod pickers;
pub mod prompts;
mod custom_keys;
pub mod multiplayer;
mod tabs;
pub mod render;
pub mod screens;
pub mod settings_ui;
pub mod textbox;
pub mod theme;
pub mod widget;

use mod_api::{ClientHost, Flow, ScreenRenderPostEvent};
use std::cell::{Cell, RefCell};
use widget::*;

pub const OPEN_GUI: &str = "key.meteor-client.open-gui";
pub const OPEN_GUI_KEY: &str = "key.keyboard.right.shift";
pub const OPEN_COMMANDS: &str = "key.meteor-client.open-commands";
pub const OPEN_COMMANDS_KEY: &str = "key.keyboard.period";

pub fn vanilla_width(text: &str) -> f64 {
    VANILLA.with(|f| (f.borrow())(text))
}

thread_local! {
    /// Text widths in the vanilla font, for when the custom font is off.
    static VANILLA: RefCell<Box<dyn Fn(&str) -> f64>> = RefCell::new(Box::new(|t: &str| t.chars().count() as f64 * 6.0));
    static STACK: RefCell<Vec<Screen>> = RefCell::default();
    /// The top screen is one of the HUD's: also asked for while the stack is in use.
    static HUD_SCREEN: Cell<bool> = const { Cell::new(false) };
    static QUEUE: RefCell<Vec<Action>> = RefCell::default();
    static QUIET: RefCell<Vec<Action>> = RefCell::default();
    static BINDING: Cell<bool> = Cell::new(false);
    static WINDOW_WIDTH: Cell<f64> = const { Cell::new(1920.0) };
    static IN_WORLD: Cell<bool> = const { Cell::new(false) };
    /// The last press: when, with which button, and whether it is the second of two.
    static LAST_PRESS: Cell<(Option<std::time::Instant>, i32, bool)> = const { Cell::new((None, -1, false)) };
    /// `WBlockPosEdit` waiting for a click on a block: the screens to come back to, and its `set`.
    #[allow(clippy::type_complexity)]
    static PICKING: RefCell<Option<(Vec<Screen>, std::rc::Rc<dyn Fn([i32; 3])>)>> = const { RefCell::new(None) };
    static TYPING: Cell<bool> = const { Cell::new(false) };
    static RELAYOUT: Cell<bool> = Cell::new(false);
    static MOUSE: Cell<[f64; 2]> = Cell::new([0.0; 2]);
    static TOOLTIP: RefCell<(String, f64)> = RefCell::default();
}

/// What a screen is, so it can be built again.
#[derive(Clone)]
pub enum Page {
    Tab(screens::Tab),
    Module(std::rc::Rc<crate::module::Module>),
    HudEditor(std::rc::Rc<RefCell<hud_screens::Editor>>),
    /// A [`Page::Custom`] of the HUD editor, with the element it is about.
    HudScreen(std::rc::Rc<dyn Fn(&theme::Theme, [f64; 2]) -> Box<dyn Widget>>, Option<std::rc::Rc<crate::systems::hud::Element>>),
    Custom(std::rc::Rc<dyn Fn(&theme::Theme, [f64; 2]) -> Box<dyn Widget>>),
    /// A [`Page::Custom`] that takes no input but Escape while the cell is set
    /// (`locked` with `lockedAllowClose`).
    Locked(std::rc::Rc<Cell<bool>>, std::rc::Rc<dyn Fn(&theme::Theme, [f64; 2]) -> Box<dyn Widget>>),
    /// A [`Page::Custom`] that Escape does not close (`shouldCloseOnEsc`).
    Stays(std::rc::Rc<dyn Fn(&theme::Theme, [f64; 2]) -> Box<dyn Widget>>),
    /// A [`Page::Custom`] with its `toClipboard` (`false`) and `fromClipboard` (`true`).
    Copied(std::rc::Rc<dyn Fn(&dyn ClientHost, bool)>, std::rc::Rc<dyn Fn(&theme::Theme, [f64; 2]) -> Box<dyn Widget>>),
    /// The proxies and accounts screens: [`Page::Custom`] with a system to copy and paste.
    System(multiplayer::System, std::rc::Rc<dyn Fn(&theme::Theme, [f64; 2]) -> Box<dyn Widget>>),
}

pub struct Screen {
    pub page: Page,
    pub root: Box<dyn Widget>,
    /// Window size the root was built for.
    win: [f64; 2],
    /// Scale the root was built with: a new one builds it again.
    scale: f64,
    anim: f64,
    laid: bool,
    /// Escape was pressed on the last screen: it fades out first.
    closing: bool,
    /// Ctrl+9 (Cmd+9 on a Mac): `GuiDebugRenderer`.
    debug: bool,
}

pub fn start_binding() {
    BINDING.set(true);
}
pub fn stop_binding() {
    BINDING.set(false);
    relayout();
}
pub fn relayout() {
    RELAYOUT.set(true);
}

/// Runs `f` with a writable host after the current event.
pub fn later(f: impl FnOnce(&mut dyn ClientHost) + 'static) {
    QUEUE.with_borrow_mut(|q| q.push(Box::new(f)));
}

/// [`later`] for what does not change a screen.
pub fn later_quietly(f: impl FnOnce(&mut dyn ClientHost) + 'static) {
    QUIET.with_borrow_mut(|q| q.push(Box::new(f)));
}

pub(crate) fn window_size(host: &dyn ClientHost) -> [f64; 2] {
    host.window_size().map_or([1920.0, 1080.0], |[w, h]| [w as f64, h as f64])
}
/// `mc.gui.screen().width`
pub(crate) fn gui_width(host: &dyn ClientHost) -> f32 {
    (window_size(host)[0] / gui_scale(host)).ceil() as f32
}
pub(crate) fn gui_scale(host: &dyn ClientHost) -> f64 {
    let g = host.gui_scale().unwrap_or(0) as f64;
    if g > 0.0 {
        return g;
    }
    let [w, h] = window_size(host);
    (w / 320.0).min(h / 240.0).floor().max(1.0)
}

/// `Utils.getWindowWidth()`, for widgets being built.
pub(crate) fn window_width() -> f64 {
    WINDOW_WIDTH.get()
}
/// `Utils.canUpdate()`, for widgets being built.
pub(crate) fn in_world() -> bool {
    IN_WORLD.get()
}
/// `MouseButtonEvent`'s `doubled`: the second press of a button within a quarter of a second.
pub(crate) fn doubled() -> bool {
    LAST_PRESS.get().2
}

/// The "Click" button of `WBlockPosEdit`.
pub fn pick_block(host: &mut dyn ClientHost, set: std::rc::Rc<dyn Fn([i32; 3])>) {
    crate::chat::info_prefix(host, "Marker", "Click!\nRight click to pick a new position.\nLeft click to cancel.");
    let screens = STACK.with_borrow_mut(std::mem::take);
    PICKING.with_borrow_mut(|p| *p = Some((screens, set)));
    host.mod_screen_close(crate::ID);
}

/// A click on a block: gives its place to the waiting editor (`None` for a left click) and opens the screens again.
pub fn block_picked(pos: Option<[i32; 3]>) -> bool {
    let Some((screens, set)) = PICKING.with_borrow_mut(Option::take) else { return false };
    if let Some(pos) = pos {
        set(pos);
    }
    later_quietly(move |host| {
        if host.mod_screen_open(crate::ID) {
            STACK.with_borrow_mut(|s| *s = screens);
            rebuild(host);
        }
    });
    true
}

fn build(page: Page, win: [f64; 2], anim: f64) -> Screen {
    let th = theme::get();
    WINDOW_WIDTH.set(win[0]);
    let root = screens::build(&th, &page, win);
    let mut screen = Screen { page, root, win, scale: th.scale.get(), anim, laid: false, closing: false, debug: false };
    // widgets have their places before the first frame, so early input lands
    layout(&mut screen, &th);
    screen.laid = false;
    screen
}

/// `mc.gui.setScreen(new ..)`, from a queued action.
pub fn open(host: &mut dyn ClientHost, page: Page) {
    IN_WORLD.set(host.local_player().is_some());
    let first = STACK.with_borrow(Vec::is_empty) || host.mod_screen() != Some(crate::ID);
    if first && !host.mod_screen_open(crate::ID) {
        return;
    }
    let win = window_size(host);
    if first || matches!(page, Page::Tab(screens::Tab::Modules)) {
        screens::clear_search();
    }
    let screen = build(page, win, if first { 0.0 } else { 1.0 });
    STACK.with_borrow_mut(|s| {
        if first {
            s.clear();
        }
        // a tab screen replaces the tab screen under it
        if let Some(under) = s.last_mut() {
            close_texts(host, under);
        }
        if matches!(screen.page, Page::Tab(_)) {
            s.iter().for_each(|s| left(&s.page));
            s.clear();
        }
        s.push(screen);
    });
}

/// Keeps [`hud_screen_open`] in step with the screen on top.
fn note_top(host: &dyn ClientHost) {
    let top = STACK.with_borrow(|s| {
        s.last().is_some_and(|t| {
            matches!(t.page, Page::Tab(screens::Tab::Hud) | Page::HudEditor(_) | Page::HudScreen(..))
        })
    });
    HUD_SCREEN.set(top && host.mod_screen() == Some(crate::ID));
}

/// Whether the screen came from Options > Mods, and closes back to it.
static FROM_MODS_PAGE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The Config button of the mod's entry in Options > Mods; its (empty) screen is up already.
pub fn opened_from_mods_page() {
    FROM_MODS_PAGE.store(true, std::sync::atomic::Ordering::Relaxed);
    later(|host| open(host, Page::Tab(screens::Tab::Modules)));
}
pub fn take_opened_from_mods_page() -> bool {
    FROM_MODS_PAGE.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// `setScreen` of a screen without a parent: a Peek screen on top goes for the next one.
pub fn open_instead(host: &mut dyn ClientHost, page: Page) {
    let over = host.mod_screen() == Some(crate::ID) && STACK.with_borrow(|s| matches!(s.last().map(|t| &t.page), Some(Page::Custom(_))));
    if over { replace(host, page) } else { open(host, page) }
}

/// `setScreen` of a screen with this one's parent.
pub fn replace(host: &mut dyn ClientHost, page: Page) {
    BINDING.set(false);
    let screen = build(page, window_size(host), 1.0);
    STACK.with_borrow_mut(|s| {
        if let Some(mut closed) = s.pop() {
            close_texts(host, &mut closed);
        }
        s.push(screen);
    });
}

/// `onClose()`: back to the screen below, or out of the GUI.
pub fn back(host: &mut dyn ClientHost) {
    let fades = host.local_player().is_some()
        && STACK.with_borrow_mut(|s| match s.as_mut_slice() {
            [last] => {
                last.closing = true;
                true
            }
            _ => false,
        });
    if !fades {
        leave(host);
    }
}

/// `closeInternal()`
fn leave(host: &mut dyn ClientHost) {
    BINDING.set(false);
    let empty = STACK.with_borrow_mut(|s| {
        if let Some(mut closed) = s.pop() {
            close_texts(host, &mut closed);
            left(&closed.page);
        }
        if let Some(top) = s.last_mut() {
            top.laid = false;
            top.closing = false;
        }
        s.is_empty()
    });
    if empty {
        close(host);
    } else if STACK.with_borrow(|s| matches!(s.last().map(|t| &t.page), Some(Page::Tab(screens::Tab::Modules)))) {
        rebuild(host);
        // the search box lost the keyboard when the screen went
        STACK.with_borrow_mut(|s| {
            if let Some(top) = s.last_mut() {
                close_texts(host, top);
            }
        });
    }
}

/// `onClosed`.
fn left(page: &Page) {
    if matches!(page, Page::Tab(screens::Tab::Config)) {
        later(prompts::check_prefix);
    }
    if matches!(page, Page::Tab(screens::Tab::PathManager)) {
        later_quietly(|host| crate::pathing::settings::save(host));
    }
}

/// Text boxes apply what was typed when their screen goes.
fn close_texts(host: &dyn ClientHost, screen: &mut Screen) {
    with_cx(host, |cx| {
        let mut r = render::Renderer::new();
        visit(screen.root.as_mut(), &mut |w| {
            if let Some(focus) = w.focus() {
                if std::mem::take(focus) {
                    w.draw(cx, &mut r, [-1.0; 2], 0.0);
                }
            }
        });
    });
}

pub fn close(host: &mut dyn ClientHost) {
    TYPING.set(false);
    BINDING.set(false);
    let mut screens = STACK.with_borrow_mut(std::mem::take);
    for s in &mut screens {
        close_texts(host, s);
        left(&s.page);
    }
    host.mod_screen_close(crate::ID);
    crate::systems::save();
}

/// Builds the top screen again, keeping how far its views were scrolled.
pub fn rebuild(host: &dyn ClientHost) {
    let win = window_size(host);
    STACK.with_borrow_mut(|s| {
        let Some(mut top) = s.pop() else { return };
        let mut scrolls = Vec::new();
        visit(top.root.as_mut(), &mut |w| {
            if let Some(v) = (w as &mut dyn std::any::Any).downcast_mut::<containers::View>() {
                scrolls.push(v.scroll_position());
            }
        });
        let mut new = build(top.page, win, 1.0);
        let mut i = 0;
        visit(new.root.as_mut(), &mut |w| {
            if let Some(v) = (w as &mut dyn std::any::Any).downcast_mut::<containers::View>() {
                v.set_scroll(scrolls.get(i).copied().unwrap_or(0.0));
                i += 1;
            }
        });
        s.push(new);
    });
}

fn with_cx<R>(host: &dyn ClientHost, f: impl FnOnce(&mut Cx) -> R) -> R {
    let mut queue = Vec::new();
    let mut cx = Cx { th: theme::get(), host, win: window_size(host), queue: &mut queue, mods: 0, dirty: false, view_over: true };
    let out = f(&mut cx);
    let dirty = cx.dirty;
    if dirty {
        relayout();
    }
    QUEUE.with_borrow_mut(|q| q.append(&mut queue));
    out
}

/// Runs `f` on the top screen. `None` when the GUI is not the open screen.
fn with_screen<R>(host: &dyn ClientHost, mods: u32, f: impl FnOnce(&mut Cx, &mut Screen) -> R) -> Option<R> {
    if host.mod_screen() != Some(crate::ID) {
        return None;
    }
    STACK.with(|s| {
        let mut s = s.try_borrow_mut().ok()?;
        let screen = s.last_mut()?;
        Some(with_cx(host, |cx| {
            cx.mods = mods;
            f(cx, screen)
        }))
    })
}

/// [`with_screen`] for input, which a locked screen takes and ignores.
fn with_input(host: &dyn ClientHost, mods: u32, f: impl FnOnce(&mut Cx, &mut Screen)) -> Option<()> {
    with_screen(host, mods, |cx, screen| {
        if !matches!(&screen.page, Page::Locked(l, _) if l.get()) {
            f(cx, screen);
        }
    })
}

fn layout(screen: &mut Screen, th: &theme::Theme) {
    screen.root.calculate_size(th);
    let b = screen.root.base_mut();
    (b.x, b.y, b.w, b.h) = (0.0, 0.0, screen.win[0], screen.win[1]);
    screen.root.calculate_positions(th);
    screen.laid = true;
}

fn gui_mouse(host: &dyn ClientHost, at: [f32; 2]) -> [f64; 2] {
    let g = gui_scale(host);
    [at[0] as f64 * g, at[1] as f64 * g]
}

/// `HudEditorScreen.isOpen()`, which the HUD tab counts for too.
pub fn hud_screen_open() -> bool {
    HUD_SCREEN.get()
}

/// `screen_render_post`.
pub fn render(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    TYPING.set(false);
    IN_WORLD.set(host.local_player().is_some());
    let mouse = gui_mouse(host, event.screen.mouse);
    let gs = gui_scale(host);
    let ticks = event.draw.game_time_delta_ticks() as f64;
    let delta = (ticks / 20.0).clamp(0.0, 0.1);
    let draw = &mut *event.draw;
    if is_open(host) {
        crate::systems::hud::get().render(host, draw, false, ticks);
    }
    let stale = with_screen(host, 0, |cx, screen| {
        if screen.win != cx.win || screen.scale != cx.th.scale.get() {
            return true;
        }
        if RELAYOUT.replace(false) || !screen.laid {
            let first = !screen.laid;
            layout(screen, &cx.th);
            // what moved under a still mouse counts as pointed at
            screen.root.mouse_moved(cx, mouse, mouse);
            if first {
                layout(screen, &cx.th);
            }
        }
        follow(cx, screen, mouse);
        screen.anim = (screen.anim + if screen.closing { -ticks } else { ticks } / 20.0 * 14.0).clamp(0.0, 1.0);
        if screen.closing && screen.anim == 0.0 {
            cx.later(leave);
        }
        theme::disable_hover(false);
        let mut r = render::Renderer::new();
        r.alpha = screen.anim;
        screen.root.render(cx, &mut r, mouse, delta);
        let tip = tooltip(cx, &mut r, mouse, delta);
        if screen.debug {
            let mut boxes = Vec::new();
            debug_boxes(screen.root.as_mut(), &mut boxes);
            boxes.extend(tip);
            r.overlay(move |r| {
                r.alpha = 1.0;
                for (b, c) in boxes {
                    debug_box(r, b, c);
                }
            });
        }
        if cx.dirty {
            relayout();
        }
        r.finish(draw, cx.host, gs);
        false
    });
    if stale == Some(true) {
        rebuild(host);
    }
}

const DEBUG_CELL: theme::Col = theme::Col::new(25, 225, 25);
const DEBUG_WIDGET: theme::Col = theme::Col::new(25, 25, 225);
type DebugBox = ([f64; 4], theme::Col);

/// `GuiDebugRenderer.renderWidget`
fn debug_boxes(w: &mut dyn Widget, out: &mut Vec<DebugBox>) {
    let b = w.base();
    if b.hidden {
        return;
    }
    out.push(([b.x, b.y, b.w, b.h], DEBUG_WIDGET));
    for c in w.children() {
        if !c.widget.base().hidden {
            out.push(([c.x, c.y, c.w, c.h], DEBUG_CELL));
            debug_boxes(c.widget.as_mut(), out);
        }
    }
}

/// `GuiDebugRenderer.lineBox`
fn debug_box(r: &mut render::Renderer, [x, y, w, h]: [f64; 4], c: theme::Col) {
    r.line_segment([x, y], [x + w, y], c);
    r.line_segment([x + w, y], [x + w, y + h], c);
    r.line_segment([x, y], [x, y + h], c);
    r.line_segment([x, y + h], [x + w, y + h], c);
}

/// `GuiDebugRenderer.mouseReleased`: logs the widgets under the mouse.
fn debug_log(w: &mut dyn Widget, m: [f64; 2], depth: i32) {
    eprintln!("[meteor-client] {} {depth}", w.class());
    for c in w.children() {
        let b = c.widget.base();
        if !b.hidden && (b.x..=b.x + b.w).contains(&m[0]) && (b.y..=b.y + b.h).contains(&m[1]) {
            debug_log(c.widget.as_mut(), m, depth + 1);
        }
    }
}

/// The tooltip fades in by the mouse. Its boxes, for the debug view.
fn tooltip(cx: &mut Cx, r: &mut render::Renderer, mouse: [f64; 2], delta: f64) -> Vec<DebugBox> {
    let now = r.tooltip.take();
    let (text, anim) = TOOLTIP.with_borrow_mut(|t| {
        match &now {
            Some(s) => {
                t.0 = s.clone();
                t.1 = (t.1 + delta * 14.0).min(1.0);
            }
            None => t.1 = (t.1 - delta * 14.0).max(0.0),
        }
        t.clone()
    });
    if anim <= 0.0 || text.is_empty() {
        return Vec::new();
    }
    let th = cx.th.clone();
    let (pad, w, h) = (th.s(4.0), th.text_width(&text, false), th.text_height(false));
    // kept inside the window
    let x = (mouse[0] + 12.0).min(cx.win[0] - (pad + w + pad).round());
    let y = (mouse[1] + 12.0).min(cx.win[1] - (pad + h + pad).round());
    let alpha = r.alpha;
    r.overlay(move |r| {
        r.alpha = anim;
        r.quad(x, y, pad + w + pad, pad + h + pad, th.background.get(false, false));
        r.text(&th, &text, x + pad, y + pad, th.text.get(), false);
        r.alpha = alpha;
    });
    let text = [x + pad, y + pad, w, h];
    vec![([x, y, pad + w + pad, pad + h + pad], DEBUG_WIDGET), (text, DEBUG_CELL), (text, DEBUG_WIDGET)]
}

/// The game tells a screen where the mouse is before it tells it of a button.
fn follow(cx: &mut Cx, screen: &mut Screen, m: [f64; 2]) {
    let last = MOUSE.replace(m);
    if last != m {
        screen.root.mouse_moved(cx, m, last);
    }
}

pub fn pressed(host: &dyn ClientHost, at: [f32; 2], button: i32, mods: u32) -> Flow {
    let m = gui_mouse(host, at);
    let (last, same, _) = LAST_PRESS.get();
    let now = std::time::Instant::now();
    let twice = same == button && last.is_some_and(|t| now.duration_since(t).as_millis() < 250);
    LAST_PRESS.set((Some(now), button, twice));
    let taken = with_input(host, mods, |cx, screen| {
        follow(cx, screen, m);
        let e = Ev { x: m[0], y: m[1], button };
        screen.root.mouse_pressed(cx, &e, false);
        relayout();
    });
    if taken.is_some() { Flow::Cancel } else { Flow::Continue }
}

pub fn released(host: &dyn ClientHost, at: [f32; 2], button: i32, mods: u32) -> Flow {
    let m = gui_mouse(host, at);
    let taken = with_input(host, mods, |cx, screen| {
        follow(cx, screen, m);
        if screen.debug && button == 1 {
            debug_log(screen.root.as_mut(), m, 0);
        }
        screen.root.mouse_released(cx, &Ev { x: m[0], y: m[1], button });
        relayout();
    });
    if taken.is_some() { Flow::Cancel } else { Flow::Continue }
}

pub fn scrolled(host: &dyn ClientHost, amount: f64) -> Flow {
    let taken = with_input(host, 0, |cx, screen| {
        // no relayout: that would put the scroll target back where the view is
        screen.root.scrolled(cx, amount);
    });
    if taken.is_some() { Flow::Cancel } else { Flow::Continue }
}

/// The key the GUI is bound to now (Options > Controls).
fn is_open_key(host: &dyn ClientHost, key: &str) -> bool {
    is_bound(host, OPEN_GUI, OPEN_GUI_KEY, key)
}

fn is_bound(host: &dyn ClientHost, id: &str, default: &str, key: &str) -> bool {
    let bound = host.all_keybinds().into_iter().find(|b| b.owner == crate::ID && b.id == id);
    bound.map_or(key == default, |b| b.key == key)
}

thread_local! {
    /// `KeyBinds.OPEN_COMMANDS` was clicked since the last tick.
    static COMMANDS_CLICKED: Cell<bool> = const { Cell::new(false) };
    static OPENS_DRAFT: Cell<bool> = const { Cell::new(false) };
}

/// `KeyMapping.click`, with no screen open.
pub fn click_open_commands(host: &dyn ClientHost, key: &str) {
    if is_bound(host, OPEN_COMMANDS, OPEN_COMMANDS_KEY, key) {
        COMMANDS_CLICKED.set(true);
    }
}

/// `MeteorClient.onTick`. A screen that opened in between has released every mapping, clicks included.
pub fn open_commands_tick(host: &mut dyn ClientHost) {
    if COMMANDS_CLICKED.replace(false) && host.current_screen().is_none() {
        OPENS_DRAFT.set(true);
        let prefix = crate::systems::config::get().prefix.get();
        if let Err(e) = host.open_chat(&prefix) {
            eprintln!("[meteor-client] Failed to open the chat: {e}");
        }
        OPENS_DRAFT.set(false);
    }
}

/// Whether the chat that opens now is Meteor's (`src/mixin/gui/draft_chat.rs`).
pub fn opens_draft() -> bool {
    OPENS_DRAFT.get()
}

pub fn key_pressed(host: &dyn ClientHost, key: &str, repeat: bool, mods: u32) -> Flow {
    if key == "key.keyboard.escape" && with_screen(host, mods, |cx, s| {
        let locked = matches!(&s.page, Page::Locked(l, _) if l.get());
        if locked {
            cx.later(back);
        }
        locked
    }) == Some(true)
    {
        return Flow::Cancel;
    }
    let taken = with_input(host, mods, |cx, screen| {
        if BINDING.get() {
            return;
        }
        relayout();
        if screen.root.key_pressed(cx, key, repeat) || repeat {
            return;
        }
        match key.strip_prefix("key.keyboard.").unwrap_or(key) {
            "escape" if matches!(screen.page, Page::Stays(_)) => {}
            "escape" => cx.later(back),
            "tab" => next_text_box(screen.root.as_mut()),
            "f" if textbox::mods_match(mods, textbox::CTRL) => screens::focus_search(screen.root.as_mut()),
            k @ ("c" | "v") if textbox::mods_match(mods, textbox::CTRL) => screens::clipboard(cx.host, &cx.th, &screen.page, k == "v"),
            _ if is_open_key(cx.host, key) && !TYPING.get() && matches!(screen.page, Page::Tab(_)) => cx.later(back),
            _ => {}
        }
    });
    if taken.is_some() { Flow::Cancel } else { Flow::Continue }
}

fn next_text_box(root: &mut dyn Widget) {
    let mut focused = Vec::new();
    visit(root, &mut |w| {
        if let Some(f) = w.focus() {
            focused.push(*f);
        }
    });
    if focused.is_empty() {
        return;
    }
    let next = focused.iter().position(|&f| f).map_or(0, |i| (i + 1) % focused.len());
    let mut i = 0;
    visit(root, &mut |w| {
        if w.focus().is_some() {
            if let Some(t) = (w as &mut dyn std::any::Any).downcast_mut::<textbox::TextBox>().filter(|_| i == next) {
                t.focus_end();
            } else if let Some(f) = w.focus() {
                *f = i == next;
            }
            i += 1;
        }
    });
}

/// A key release: the one a listening keybind button takes.
pub fn key_released(host: &dyn ClientHost, key: &str, mods: u32) -> Flow {
    let taken = with_input(host, mods, |cx, screen| {
        if key == "key.keyboard.9" && textbox::mods_match(mods, textbox::CTRL) {
            screen.debug = !screen.debug;
            return;
        }
        if !BINDING.get() {
            if matches!(key.strip_prefix("key.keyboard.").unwrap_or(key), "enter" | "keypad.enter") {
                visit(screen.root.as_mut(), &mut |w| {
                    if let Some(e) = (w as &mut dyn std::any::Any).downcast_mut::<controls::OnEnter>() {
                        (e.action)(cx);
                    }
                    if let Some(b) = (w as &mut dyn std::any::Any).downcast_mut::<controls::PlusMinus>() {
                        if b.enter {
                            (b.action)(cx, 0);
                        }
                    }
                    if let Some(b) = (w as &mut dyn std::any::Any).downcast_mut::<controls::Button>() {
                        if b.enter {
                            (b.action)(cx, 0);
                        }
                    }
                });
            }
            return;
        }
        visit(screen.root.as_mut(), &mut |w| {
            if let Some(k) = (w as &mut dyn std::any::Any).downcast_mut::<controls::KeyButton>() {
                if k.listening {
                    k.bind(cx, key);
                }
            }
        });
    });
    if taken.is_some() { Flow::Cancel } else { Flow::Continue }
}

pub fn char_typed(host: &dyn ClientHost, c: char) -> Flow {
    let taken = with_input(host, 0, |cx, screen| {
        if !BINDING.get() {
            screen.root.char_typed(cx, c);
            relayout();
        }
    });
    if taken.is_some() { Flow::Cancel } else { Flow::Continue }
}

/// `render_frame_post`: what the widgets asked for.
pub fn apply(host: &mut dyn ClientHost) {
    note_top(host);
    crate::files::poll(host);
    for a in QUIET.with_borrow_mut(std::mem::take) {
        a(host);
    }
    loop {
        let actions = QUEUE.with_borrow_mut(std::mem::take);
        if actions.is_empty() {
            break;
        }
        for a in actions {
            a(host);
        }
        relayout();
        note_top(host);
    }
}

/// The game closed the screen itself.
pub fn closed(host: &dyn ClientHost) {
    if host.mod_screen() != Some(crate::ID) {
        return;
    }
    let had = STACK.with(|s| s.try_borrow_mut().map(|mut s| !std::mem::take(&mut *s).is_empty()).unwrap_or(false));
    if had {
        TYPING.set(false);
        BINDING.set(false);
        crate::systems::save();
    }
}

pub fn is_open(host: &dyn ClientHost) -> bool {
    host.mod_screen() == Some(crate::ID) && STACK.with(|s| s.try_borrow().map_or(true, |s| !s.is_empty()))
}

/// `GuiKeyEvents.canUseKeys`: no text box of Meteor's own has the keyboard.
pub fn can_use_keys() -> bool {
    !TYPING.get()
}
pub fn text_box_focused() {
    TYPING.set(true);
}

pub fn is_binding() -> bool {
    BINDING.get()
}

/// The open-GUI key with no screen up.
pub fn open_if_bound(host: &mut dyn ClientHost, key: &str) {
    if is_open_key(host, key) && host.current_screen().is_none() {
        open(host, Page::Tab(screens::Tab::Modules));
    }
}
