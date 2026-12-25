//! `systems.modules.Modules`: the registry, toggling, keybinds and `modules.nbt`.
pub mod combat;
pub mod misc;
pub mod movement;
pub mod player;
pub mod render;
pub mod world;

use crate::module::{Behaviour, Info, Module};
use crate::nbt::{Compound, Tag};
use crate::settings::Settings;
use mod_api::ClientHost;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

thread_local! {
    static ALL: RefCell<Vec<Rc<Module>>> = RefCell::default();
    static ACTIVE: RefCell<Vec<Rc<Module>>> = RefCell::default();
    /// The entries of `modules.nbt` as loaded: kept for modules not ported yet.
    static LOADED: RefCell<Vec<Compound>> = RefCell::default();
    static DEACTIVATING: Cell<bool> = Cell::new(false);
}

fn random_hue() -> f32 {
    crate::utils::random() as f32
}

/// `add(new X())`. `make` creates the settings on the module's `Settings` and returns the behaviour.
pub fn add<B: Behaviour + 'static>(info: Info, make: impl FnOnce(&Settings) -> B) {
    let settings = Settings::default();
    let behaviour = Box::new(make(&settings));
    let module = Module::new(info, random_hue(), settings, behaviour);
    ALL.with_borrow_mut(|all| all.push(module));
}

pub fn register_all() {
    ALL.with_borrow_mut(Vec::clear);
    combat::register();
    player::register();
    movement::register();
    render::register();
    world::register();
    misc::register();
}

/// The modules of another mod: `register` calls [`add`] for each, from that mod's `client_setup`. Meteor's
/// comes first and has read `modules.nbt` by then, so what the file says of the new ones is applied here.
pub fn add_from_mod(host: &mut dyn ClientHost, register: impl FnOnce()) {
    let before = ALL.with_borrow(Vec::len);
    register();
    let loaded = LOADED.with_borrow(Clone::clone);
    for m in all().split_off(before) {
        m.settings.reset();
        let Some(e) = loaded.iter().find(|e| m.info.name.eq_ignore_ascii_case(e.str_or("name", ""))) else { continue };
        m.from_tag(e);
        if e.bool_or("active", false) != m.is_active() {
            toggle(&m, host);
        }
    }
}

pub fn all() -> Vec<Rc<Module>> {
    ALL.with_borrow(Clone::clone)
}
/// Active modules in the order they were switched on.
pub fn active() -> Vec<Rc<Module>> {
    ACTIVE.with_borrow(Clone::clone)
}
pub fn get(name: &str) -> Option<Rc<Module>> {
    ALL.with_borrow(|a| a.iter().find(|m| m.info.name.eq_ignore_ascii_case(name)).cloned())
}

thread_local! {
    static SCREEN_MODIFIERS: Cell<u32> = const { Cell::new(0) };
}

/// The modifiers held with the key or button of the current `screen_press`.
pub fn screen_modifiers() -> u32 {
    SCREEN_MODIFIERS.get()
}

/// A press on another screen with these modifiers.
pub fn screen_press_with(host: &dyn ClientHost, key: &str, modifiers: u32) -> bool {
    SCREEN_MODIFIERS.set(modifiers);
    screen_press(host, key)
}

/// `Modules.get().isActive(X.class)`; false while X is not ported.
pub fn is_active(name: &str) -> bool {
    get(name).is_some_and(|m| m.is_active())
}

/// A press on another screen, until a module takes it.
pub fn screen_press(host: &dyn ClientHost, key: &str) -> bool {
    for m in active() {
        if m.subscribed.get() {
            if let Ok(mut b) = m.behaviour.try_borrow_mut() {
                if b.screen_press(&m, host, key) {
                    return true;
                }
            }
        }
    }
    false
}

/// Posts an event to every active, subscribed module.
pub fn each_active(mut f: impl FnMut(&Module, &mut dyn Behaviour)) {
    for m in active() {
        if m.subscribed.get() {
            if let Ok(mut b) = m.behaviour.try_borrow_mut() {
                f(&m, b.as_mut());
            }
        }
    }
}

/// `TickEvent.Pre`, in the order of the handlers' priorities.
pub(crate) fn tick_pre(host: &mut dyn ClientHost) {
    crate::listeners::all().iter().filter_map(|l| l.tick_pre).for_each(|f| f(host));
    let mut order: Vec<(i32, Rc<Module>)> = Vec::new();
    for m in active() {
        if let Ok(b) = m.behaviour.try_borrow() {
            order.extend(b.tick_priorities().iter().map(|&p| (p, m.clone())));
        }
    }
    order.sort_by_key(|(p, _)| -p);
    for (priority, m) in order {
        // one that an earlier handler switched off hears no more
        if m.subscribed.get() && m.is_active() {
            if let Ok(mut b) = m.behaviour.try_borrow_mut() {
                b.tick_pre_at(&m, host, priority);
            }
        }
    }
}

fn in_world(host: &dyn ClientHost) -> bool {
    host.local_player().is_some()
}

/// `Module.toggle()`.
pub fn toggle(m: &Rc<Module>, host: &mut dyn ClientHost) {
    let live = m.info.run_in_main_menu || in_world(host);
    if !m.active.get() {
        m.active.set(true);
        ACTIVE.with_borrow_mut(|a| a.push(m.clone()));
        m.settings.on_activated();
        if live {
            if !DEACTIVATING.get() || m.info.run_in_main_menu {
                m.subscribed.set(true);
            }
            if let Ok(mut b) = m.behaviour.try_borrow_mut() {
                b.on_activate(m, host);
            }
            // Java's `toggle()` inside `onActivate` is done before "Toggled ..." is said
            if m.toggle_queued.replace(false) {
                toggle(m, host);
            }
        }
    } else {
        if live {
            m.subscribed.set(false);
            if let Ok(mut b) = m.behaviour.try_borrow_mut() {
                b.on_deactivate(m, host);
            }
        }
        m.active.set(false);
        ACTIVE.with_borrow_mut(|a| a.retain(|x| !Rc::ptr_eq(x, m)));
    }
}

/// Toggles asked for through [`Module::queue_toggle`].
pub fn apply_queued(host: &mut dyn ClientHost) {
    for m in all() {
        if m.toggle_queued.replace(false) {
            toggle(&m, host);
        }
    }
}

/// `onGameJoined`.
pub fn game_joined(host: &mut dyn ClientHost) {
    crate::tick_rate::joined();
    crate::fakes::clear();
    for m in active() {
        if !m.info.run_in_main_menu {
            m.subscribed.set(true);
            if let Ok(mut b) = m.behaviour.try_borrow_mut() {
                b.on_activate(&m, host);
            }
        } else if let Ok(mut b) = m.behaviour.try_borrow_mut() {
            b.game_joined(&m, host);
        }
    }
}

/// `SendMessageEvent`. True: a module cancelled it.
pub fn send_message(host: &mut dyn ClientHost, message: &mut String) -> bool {
    let mut cancelled = false;
    each_active(|m, b| b.send_message(m, &mut *host, message, &mut cancelled));
    cancelled
}

/// `onGameLeft`.
pub fn game_left(host: &mut dyn ClientHost) {
    crate::mobs::clear();
    crate::rotations::clear();
    each_active(|m, b| b.game_left(m, host));
    apply_queued(host);
    DEACTIVATING.set(true);
    for m in active() {
        if !m.info.run_in_main_menu {
            m.subscribed.set(false);
            if let Ok(mut b) = m.behaviour.try_borrow_mut() {
                b.on_deactivate(&m, host);
            }
        }
    }
    DEACTIVATING.set(false);
}

/// `onKey` / `onMouseClick`: module keybinds. The caller has checked that no screen is open.
pub fn key_action(host: &mut dyn ClientHost, key: &str, modifiers: u32, press: bool) {
    let all = all();
    let modded = all.iter().any(|m| {
        let k = m.keybind.borrow();
        k.has_mods() && k.matches(key, modifiers)
    });
    for m in &all {
        let hit = {
            let k = m.keybind.borrow();
            !(modded && !k.has_mods()) && k.matches(key, modifiers)
        };
        if hit && (press || (m.toggle_on_bind_release.get() && m.is_active())) {
            toggle(m, host);
            m.send_toggled_msg(host);
        }
    }
}

/// `KeybindSetting`: actions run on release while their module is on.
pub fn setting_key_actions(key: &str, modifiers: u32) {
    for m in active() {
        let actions: Vec<_> = m.settings.all().iter().filter_map(|s| s.key_action(key, modifiers)).collect();
        actions.iter().for_each(|a| a());
    }
}

/// `onOpenScreen`: hold-to-use modules are released.
pub fn release_held(host: &mut dyn ClientHost) {
    for m in all() {
        if m.toggle_on_bind_release.get() && m.is_active() {
            toggle(&m, host);
            m.send_toggled_msg(host);
        }
    }
}

pub fn load(host: &mut dyn ClientHost) {
    for m in all() {
        m.settings.reset();
    }
    if let Some(tag) = crate::systems::read("modules") {
        apply(host, &tag);
    }
}

/// `load(folder)` of a profile.
pub fn load_from(host: &mut dyn ClientHost, folder: &str) {
    for m in all() {
        m.settings.reset();
    }
    if let Some(tag) = crate::systems::read(&format!("{folder}/modules")) {
        apply(host, &tag);
    }
}

/// `Modules.fromTag`.
pub fn apply(host: &mut dyn ClientHost, tag: &Compound) {
    let entries: Vec<Compound> = tag.list("modules").iter().filter_map(Tag::as_compound).cloned().collect();
    LOADED.set(entries.clone());
    for m in all() {
        if m.is_active() {
            toggle(&m, host);
        }
    }
    for e in &entries {
        if let Some(m) = get(e.str_or("name", "")) {
            m.from_tag(e);
            if e.bool_or("active", false) != m.is_active() {
                toggle(&m, host);
            }
        }
    }
}

pub fn save() {
    crate::systems::write("modules", &to_tag());
}

/// `Modules.toTag`; modules this port does not have keep what the file said.
pub fn to_tag() -> Compound {
    let loaded = LOADED.with_borrow(Clone::clone);
    let mut list = Vec::new();
    let mut written = Vec::new();
    for e in &loaded {
        match get(e.str_or("name", "")) {
            Some(m) => {
                if let Some(t) = m.to_tag() {
                    list.push(Tag::Compound(t));
                }
                written.push(m.info.name);
            }
            None => list.push(Tag::Compound(e.clone())),
        }
    }
    for m in all() {
        if !written.contains(&m.info.name) {
            if let Some(t) = m.to_tag() {
                list.push(Tag::Compound(t));
            }
        }
    }
    let mut root = Compound::new();
    root.put("modules", Tag::list(list));
    root
}

/// `Module.enable()`.
pub fn enable(m: &Rc<Module>, host: &mut dyn ClientHost) {
    if !m.is_active() {
        toggle(m, host);
    }
}

/// `ItemUseCrosshairTargetEvent`: whether a module clears the target.
pub fn item_use_no_target() -> bool {
    let mut none = false;
    each_active(|m, b| none |= b.item_use_no_target(m));
    none
}

/// `StartBreakingBlockEvent`; true cancels it.
pub fn start_breaking(pos: [i32; 3], face: [i32; 3], breakable: bool) -> bool {
    if crate::gui::block_picked(None) {
        return true;
    }
    let mut cancel = false;
    each_active(|m, b| cancel = cancel || b.start_breaking_high(m, pos, breakable));
    if cancel {
        return true;
    }
    each_active(|m, b| cancel = cancel || b.start_breaking(m, pos, face, breakable));
    cancel
}

/// `InteractBlockEvent`; true cancels it.
pub fn interact_block(pos: [i32; 3], offhand: bool) -> bool {
    let mut cancel = false;
    each_active(|m, b| cancel = cancel || b.interact_block(m, pos, offhand));
    BLOCK_REFUSED.set(cancel);
    cancel
}

thread_local! {
    /// The last `InteractBlockEvent` was cancelled: `useItemOn` answers FAIL, which swings no hand.
    pub static BLOCK_REFUSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `InteractEntityEvent`; true cancels it.
pub fn interact_entity(host: &dyn ClientHost, e: mod_api::EntityRef, offhand: bool) -> bool {
    let mut cancel = false;
    each_active(|m, b| cancel = cancel || b.interact_entity(m, host, e, offhand));
    cancel
}

pub fn sign_sent(lines: [String; 4], front: bool) {
    each_active(|m, b| b.sign_sent(m, lines.clone(), front));
}

/// True keeps the sign editor shut.
pub fn sign_opening(pos: [i32; 3]) -> bool {
    let mut cancel = false;
    each_active(|m, b| cancel |= b.sign_opening(m, pos));
    cancel
}

pub fn block_used(pos: [i32; 3]) {
    render::better_tooltips::echest_clicked(pos);
    each_active(|m, b| b.block_used(m, pos));
}

/// `InteractItemEvent`.
pub fn interact_item(host: &dyn ClientHost, offhand: bool) -> bool {
    let mut done = false;
    each_active(|m, b| done = done || b.interact_item(m, host, offhand));
    done
}

/// `DropItemsEvent`; true cancels it.
pub fn drop_item(host: &dyn ClientHost, stack: &mod_api::ItemStack) -> bool {
    let mut keep = false;
    each_active(|m, b| keep = keep || b.drop_item(m, host, stack));
    keep
}

/// `DoItemUseEvent`.
pub fn item_use(host: &dyn ClientHost, eye: [f64; 3], look: [f64; 3]) -> bool {
    let mut done = false;
    each_active(|m, b| done = done || b.item_use(m, host, eye, look));
    done
}

/// `StoppedUsingItemEvent` / `FinishUsingItemEvent`.
pub fn using_ended(host: &mut dyn ClientHost) {
    each_active(|m, b| b.using_ended(m, &mut *host));
}

/// `InteractBlockEvent` for a position setting being picked: `true` cancels it.
pub fn pick_block(pos: [i32; 3]) -> bool {
    crate::gui::block_picked(Some(pos))
}
