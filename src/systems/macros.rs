//! `systems.macros.Macros` and `macros.nbt`.
use crate::nbt::{Compound, Tag};
use crate::settings::*;
use mod_api::ClientHost;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub struct Macro {
    pub settings: Settings,
    pub name: Setting<String>,
    pub messages: Setting<Vec<String>>,
    pub keybind: Setting<Keybind>,
    scripts: RefCell<Vec<Rc<crate::starscript::Script>>>,
    dirty: Rc<Cell<bool>>,
}

impl Macro {
    pub fn new() -> Rc<Macro> {
        let settings = Settings::default();
        let g = settings.default_group();
        let name = g.add(string("name", "The name of the macro.", ""));
        let dirty = Rc::new(Cell::new(false));
        let changed = dirty.clone();
        let messages = g.add(
            strings("messages", "The messages for the macro to send.", &[]).on_changed(move |_| changed.set(true)).starscript(),
        );
        let keybind = g.add(keybind("keybind", "The bind to run the macro.", Keybind::none()));
        Rc::new(Macro { settings, name, messages, keybind, scripts: RefCell::default(), dirty })
    }
    /// `onAction`
    pub fn run(&self, host: &mut dyn ClientHost) {
        use crate::starscript::meteor;
        if self.dirty.replace(false) {
            self.scripts.replace(self.messages.get().iter().filter_map(|m| meteor::compile(m, "Macro")).collect());
        }
        for script in self.scripts.borrow().iter() {
            if let Some(message) = meteor::run(&*host, script, "Macro") {
                let _ = host.send_chat(&message);
            }
        }
    }
}

thread_local! {
    static MACROS: RefCell<Vec<Rc<Macro>>> = RefCell::default();
}

pub fn all() -> Vec<Rc<Macro>> {
    MACROS.with_borrow(Clone::clone)
}

/// `Macros.onKey`: the first macro bound to `key` runs. The caller has checked that no screen is open.
pub fn on_key(host: &mut dyn ClientHost, key: &str, modifiers: u32) {
    if let Some(m) = all().into_iter().find(|m| m.keybind.get().matches(key, modifiers)) {
        m.run(host);
    }
}

/// `EditMacroScreen.save`.
pub fn commit(m: &Rc<Macro>, is_new: bool) -> bool {
    if m.name.get().trim().is_empty() || m.messages.with(Vec::is_empty) {
        return false;
    }
    if is_new {
        if all().iter().any(|o| o.name.get() == m.name.get()) {
            return false;
        }
        MACROS.with_borrow_mut(|all| all.push(m.clone()));
    }
    save();
    true
}

pub fn remove(m: &Rc<Macro>) {
    MACROS.with_borrow_mut(|all| all.retain(|x| !Rc::ptr_eq(x, m)));
    save();
}

pub fn to_tag() -> Compound {
    let list = all()
        .iter()
        .map(|m| {
            let mut t = Compound::new();
            t.put("settings", Tag::Compound(m.settings.to_tag()));
            Tag::Compound(t)
        })
        .collect();
    let mut t = Compound::new();
    t.put("macros", Tag::list(list));
    t
}

pub fn from_tag(tag: &Compound) {
    let list = tag
        .list("macros")
        .iter()
        .filter_map(Tag::as_compound)
        .map(|t| {
            let m = Macro::new();
            m.settings.from_tag(&t.compound("settings"));
            m
        })
        .collect();
    MACROS.set(list);
}

pub fn load() {
    if let Some(t) = super::read("macros") {
        from_tag(&t);
    }
}
pub fn save() {
    super::write("macros", &to_tag());
}
