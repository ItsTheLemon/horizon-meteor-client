//! `commands.arguments`: Meteor's own argument types.
use super::{Candidates, Custom, Reads, Typed};
use crate::modules;
use crate::settings::{AnySetting, Settings, text};
use crate::systems::{config, friends, macros, profiles, waypoints};
use mod_api::{ClientHost, EntityRef};
use std::cell::RefCell;
use std::rc::Rc;

/// A `PlayerInfo`.
#[derive(Clone)]
pub struct Listed {
    pub name: String,
    pub uuid: u128,
}

thread_local! {
    /// The players of the level and of the tab list, for types that are parsed without a host.
    static PLAYERS: RefCell<(Vec<(String, EntityRef)>, Vec<Listed>)> = RefCell::default();
}

/// Called each tick while the chat is open and before a command runs.
pub fn note_players(host: &dyn ClientHost) {
    let level = crate::utils::entities(host)
        .into_iter()
        .filter(|e| crate::utils::kind(host, *e) == "minecraft:player")
        .filter_map(|e| Some((e.name(host)?.to_string(), e)))
        .collect();
    let list = host.client_session().client_tab_list();
    let list = list.map_or_else(Vec::new, |l| l.entries.into_iter().map(|e| Listed { name: e.name, uuid: e.uuid }).collect());
    PLAYERS.set((level, list));
}

pub fn player(name: &str) -> Option<EntityRef> {
    PLAYERS.with_borrow(|p| p.0.iter().find(|(n, _)| crate::utils::same_name(n, name)).map(|(_, e)| *e))
}
pub fn listed(name: &str) -> Option<Listed> {
    PLAYERS.with_borrow(|p| p.1.iter().find(|l| crate::utils::same_name(&l.name, name)).cloned())
}

fn names(v: impl Iterator<Item = String>) -> Candidates {
    Candidates::Names(v.collect())
}
fn any(s: &str) -> Result<String, String> {
    Ok(s.to_owned())
}

/// `ModuleArgumentType`
pub static MODULE: Custom = Custom {
    id: "meteor:module",
    reads: Reads::String,
    parse: |s| match modules::get(s) {
        Some(m) => Ok(m.info.name.to_owned()),
        None => Err(format!("Module with name {s} doesn't exist.")),
    },
    suggest: |_| names(modules::all().iter().map(|m| m.info.name.to_owned())),
};

/// `CommandArgumentType`
pub static COMMAND: Custom = Custom {
    id: "meteor:command",
    reads: Reads::String,
    parse: |s| {
        let all = super::all();
        let found = super::get(s).or_else(|| all.iter().find(|c| c.aliases.contains(&s)).copied());
        found.map(|c| c.name.to_owned()).ok_or_else(|| format!("Command with name {s} doesn't exist."))
    },
    suggest: |_| {
        let mut out: Vec<String> = Vec::new();
        for c in super::all() {
            for n in std::iter::once(&c.name).chain(c.aliases) {
                if !out.iter().any(|o| o == n) {
                    out.push((*n).to_owned());
                }
            }
        }
        Candidates::Names(out)
    },
};

/// `FriendArgumentType`
pub static FRIEND: Custom =
    Custom { id: "meteor:friend", reads: Reads::String, parse: any, suggest: |_| names(friends::all().into_iter().map(|f| f.name)) };

/// `MacroArgumentType`
pub static MACRO: Custom = Custom {
    id: "meteor:macro",
    reads: Reads::String,
    parse: |s| super::systems::macro_named(s).map(|m| m.name.get()).ok_or_else(|| format!("Macro with name {s} doesn't exist.")),
    suggest: |_| {
        names(macros::all().iter().map(|m| {
            let name = m.name.get();
            if name.contains(' ') { format!("\"{}\"", name.replace('"', "\\\"")) } else { name }
        }))
    },
};

/// `PlayerArgumentType`
pub static PLAYER: Custom = Custom {
    id: "meteor:player",
    reads: Reads::String,
    parse: |s| player(s).map(|_| s.to_owned()).ok_or_else(|| format!("Player with name {s} doesn't exist.")),
    suggest: |_| PLAYERS.with_borrow(|p| names(p.0.iter().map(|(n, _)| n.clone()))),
};

/// `FakePlayerArgumentType`
pub static FAKE_PLAYER: Custom = Custom {
    id: "meteor:fake_player",
    reads: Reads::String,
    parse: any,
    suggest: |_| names(crate::fakeplayer::all().into_iter().map(|f| f.1)),
};

/// `PlayerListEntryArgumentType`
pub static LISTED: Custom = Custom {
    id: "meteor:player_list_entry",
    reads: Reads::String,
    parse: |s| listed(s).map(|l| l.name).ok_or_else(|| format!("Player list entry with name {s} doesn't exist.")),
    suggest: |_| PLAYERS.with_borrow(|p| names(p.1.iter().map(|l| l.name.clone()))),
};

pub fn profile(name: &str) -> Option<Rc<profiles::Profile>> {
    profiles::all().into_iter().find(|p| crate::utils::same_name(&p.name.get(), name))
}
/// `ProfileArgumentType`
pub static PROFILE: Custom = Custom {
    id: "meteor:profile",
    reads: Reads::Rest,
    parse: |s| profile(s).map(|_| s.to_owned()).ok_or_else(|| format!("Profile with name {s} doesn't exist.")),
    suggest: |_| names(profiles::all().iter().map(|p| p.name.get())),
};

pub fn waypoint(name: &str) -> Option<Rc<waypoints::Waypoint>> {
    waypoints::all().into_iter().find(|w| crate::utils::same_name(&w.name.get(), name))
}
/// `WaypointArgumentType`
pub static WAYPOINT: Custom = Custom {
    id: "meteor:waypoint",
    reads: Reads::Rest,
    parse: |s| waypoint(s).map(|_| s.to_owned()).ok_or_else(|| format!("Waypoint with name '{s}' doesn't exist.")),
    suggest: |_| names(waypoints::all().iter().map(|w| w.name.get())),
};

/// `SettingArgumentType.get(context, settings)`
pub fn setting(settings: &Settings, name: &str) -> Result<Rc<dyn AnySetting>, String> {
    settings.get(name).ok_or_else(|| format!("No such setting '{name}'."))
}
fn setting_names(settings: &Settings) -> Candidates {
    names(settings.all().iter().map(|s| s.name().to_owned()))
}
fn value_names(settings: &Settings, typed: &Typed) -> Candidates {
    match setting(settings, typed.get("setting").unwrap_or_default()) {
        Ok(s) => text::suggestions(&*s),
        Err(_) => Candidates::Names(Vec::new()),
    }
}
fn typed_module(typed: &Typed) -> Option<Rc<crate::module::Module>> {
    modules::get(typed.get("module")?)
}

/// `SettingArgumentType` of the module before it.
pub static SETTING: Custom = Custom {
    id: "meteor:setting",
    reads: Reads::String,
    parse: any,
    suggest: |t| typed_module(t).map_or(Candidates::Names(Vec::new()), |m| setting_names(&m.settings)),
};
/// `SettingValueArgumentType`
pub static VALUE: Custom = Custom {
    id: "meteor:setting_value",
    reads: Reads::Rest,
    parse: any,
    suggest: |t| typed_module(t).map_or(Candidates::Names(Vec::new()), |m| value_names(&m.settings, t)),
};
/// The two for `.settings config`.
pub static CONFIG_SETTING: Custom =
    Custom { id: "meteor:config_setting", reads: Reads::String, parse: any, suggest: |_| setting_names(&config::get().settings) };
pub static CONFIG_VALUE: Custom =
    Custom { id: "meteor:config_value", reads: Reads::Rest, parse: any, suggest: |t| value_names(&config::get().settings, t) };
