//! `systems.modules.player.NameProtect`. The mixins of the chat, the player list and the own name tag ask
//! `replace_name`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, string};
use mod_api::ClientHost;
use std::cell::{OnceCell, RefCell};

struct Options {
    name: Setting<String>,
    skin_protect: Setting<bool>,
}

thread_local! {
    static OPTIONS: OnceCell<Options> = const { OnceCell::new() };
    static USERNAME: RefCell<String> = RefCell::new("If you see this, something is wrong.".to_owned());
    /// The own name and what stands for it, while the module is on.
    static NAMES: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
}

struct NameProtect;

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "name-protect", "Hide player names and skins."),
        |settings: &Settings| {
            let g = settings.default_group();
            let name_protect = g.add(boolean("name-protect", "Hides your name client-side: in the chat, the player list and name tags.", true));
            let name = g.add(
                string("name", "Name to be replaced with.", "seasnail").visible(move || name_protect.get()),
            );
            let skin_protect = g.add(boolean("skin-protect", "Make players become Steves.", true));
            OPTIONS.with(|o| o.set(Options { name, skin_protect }).ok());
            NameProtect
        },
    );
}

fn active<R>(f: impl FnOnce(&Options) -> R) -> Option<R> {
    if !crate::modules::is_active("name-protect") {
        return None;
    }
    OPTIONS.with(|o| o.get().map(f))
}

/// `replaceName`
pub fn replace_name(text: &str) -> Option<String> {
    NAMES.with_borrow(|names| {
        let (own, name) = names.as_ref()?;
        text.contains(own.as_str()).then(|| text.replace(own.as_str(), name))
    })
}

/// Every tick and frame.
pub fn sync() {
    let names = active(|o| o.name.get()).map(|name| (USERNAME.with_borrow(Clone::clone), name));
    NAMES.set(names.filter(|(own, _)| !own.is_empty()));
}

/// `getName`.
pub fn get_name(original: String) -> String {
    active(|o| o.name.get()).filter(|n| !n.is_empty()).unwrap_or(original)
}

pub fn skin_protect() -> bool {
    active(|o| o.skin_protect.get()).unwrap_or(false)
}

impl Behaviour for NameProtect {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        USERNAME.set(crate::gui::multiplayer::user());
    }
}
