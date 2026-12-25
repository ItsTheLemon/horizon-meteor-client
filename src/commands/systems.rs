//! Commands over Meteor's own systems: modules, settings, friends, macros, profiles and waypoints.
use super::{Command, Ctx, Node, Run, Ty, arg, args, lit};
use crate::chat;
use crate::gui::{self, Page, screens::Tab};
use crate::module::{Category, Module};
use crate::modules;
use crate::settings::{Keybind, Settings, text};
use crate::systems::{config, friends, hud, macros, profiles, waypoints};
use mod_api::text::{TextHover, TextStyle};
use mod_api::{ClientHost, Text};
use std::cell::RefCell;
use std::rc::Rc;

pub static COMMANDS: &[Command] = &[
    TOGGLE, BIND, BINDS, MODULES, SETTINGS, RESET, FRIENDS, MACRO, PROFILES, WAYPOINT, RELOAD,
];

type Host<'a> = &'a mut dyn ClientHost;

pub(super) fn module(c: &Ctx) -> Result<Rc<Module>, String> {
    let name = c.str("module");
    modules::get(name).ok_or_else(|| format!("Module with name {name} doesn't exist."))
}
pub(super) fn set_active(m: &Rc<Module>, host: Host, on: bool) {
    if m.is_active() != on {
        modules::toggle(m, host);
    }
}

/// `Component.literal(text).withStyle(color, BOLD)`
pub(super) fn styled(text: impl Into<String>, color: Option<&str>, bold: bool) -> Text {
    let mut style = TextStyle::default();
    style.color = color.map(str::to_owned);
    style.bold = bold.then_some(true);
    Text::literal(text.into()).with_style(style)
}
pub(crate) fn hover(tip: Text) -> Option<TextHover> {
    Some(TextHover::Text(Box::new(tip)))
}

const TOGGLE: Command = Command::new("toggle", "Toggles a module.", &["t"], |b| {
    b.then(
        lit("all")
            .then(lit("on").executes(|_, host| {
                modules::all().iter().for_each(|m| set_active(m, host, true));
                hud::get().active.set(true);
                Ok(())
            }))
            .then(lit("off").executes(|_, host| {
                modules::active().iter().for_each(|m| modules::toggle(m, host));
                hud::get().active.set(false);
                Ok(())
            })),
    )
    .then(
        arg("module", Ty::Custom(&args::MODULE))
            .executes(|c, host| {
                let m = module(c)?;
                modules::toggle(&m, host);
                m.send_toggled_msg(host);
                Ok(())
            })
            .then(lit("on").executes(|c, host| {
                set_active(&module(c)?, host, true);
                Ok(())
            }))
            .then(lit("off").executes(|c, host| {
                set_active(&module(c)?, host, false);
                Ok(())
            })),
    )
    .then(
        lit("hud")
            .executes(|_, _| {
                let active = &hud::get().active;
                active.set(!active.get());
                Ok(())
            })
            .then(lit("on").executes(|_, _| {
                hud::get().active.set(true);
                Ok(())
            }))
            .then(lit("off").executes(|_, _| {
                hud::get().active.set(false);
                Ok(())
            })),
    )
});

thread_local! {
    /// `Modules.moduleToBind` and `awaitingKeyRelease`.
    static BINDING: RefCell<Option<(Rc<Module>, bool)>> = RefCell::default();
}

const BIND: Command = Command::new("bind", "Binds a specified module to the next pressed key.", &[], |b| {
    b.then(arg("module", Ty::Custom(&args::MODULE)).executes(|c, host| {
        let m = module(c)?;
        BINDING.set(Some((m.clone(), true)));
        m.info(host, "Press a key to bind the module to.");
        Ok(())
    }))
});

/// `Modules.onBinding`: a key or button was released. True: it was the bind.
pub fn on_binding(host: Host, key: &str, modifiers: u32) -> bool {
    let Some((m, awaiting)) = BINDING.with_borrow(Clone::clone) else { return false };
    if awaiting {
        if key == "key.keyboard.enter" || key == "key.keyboard.keypad.enter" {
            BINDING.set(Some((m, false)));
        }
        return false;
    }
    if Keybind::can_bind_to(key, modifiers) {
        m.keybind.borrow_mut().set(key, modifiers);
        let bind = m.keybind.borrow().to_string();
        m.info(host, &format!("Bound to (highlight){bind}(default)."));
    } else if key == "key.keyboard.escape" {
        *m.keybind.borrow_mut() = Keybind::none();
        m.info(host, "Removed bind.");
    } else {
        return false;
    }
    BINDING.set(None);
    true
}

const BINDS: Command = Command::new("binds", "List of all bound modules.", &[], |b| {
    b.executes(|_, host| {
        let bound: Vec<_> = modules::all().into_iter().filter(|m| m.keybind.borrow().is_set()).collect();
        chat::info(host, &format!("--- Bound Modules ((highlight){}(default)) ---", bound.len()));
        for m in bound {
            let tip = styled(crate::settings::name_to_title(&m.title), Some("blue"), true)
                .append(Text::literal("\n\n"))
                .append(styled(m.info.description, Some("white"), false));
            let piece = |text: String, color: &str| {
                let mut style = TextStyle::default();
                style.color = Some(color.to_owned());
                style.hover = hover(tip.clone());
                Text::literal(text).with_style(style)
            };
            let line = piece(m.title.clone(), "white")
                .append(piece(" - ".to_owned(), "gray"))
                .append(piece(m.keybind.borrow().to_string(), "gray"));
            chat::send_text(host, "", None, line);
        }
        Ok(())
    })
});

const MODULES: Command = Command::new("modules", "Displays a list of all modules.", &["features"], |b| {
    b.executes(|_, host| {
        let all = modules::all();
        chat::info(host, &format!("--- Modules ((highlight){}(default)) ---", all.len()));
        for category in Category::all() {
            let group: Vec<_> = all.iter().filter(|m| m.info.category == category).collect();
            let mut line = Text::literal("");
            for (i, m) in group.iter().enumerate() {
                let tip = Text::literal("")
                    .append(styled(m.title.clone(), Some("blue"), true))
                    .append(Text::literal("\n"))
                    .append(styled(m.info.name, Some("gray"), false))
                    .append(Text::literal("\n\n"))
                    .append(styled(m.info.description, Some("white"), false));
                let mut style = TextStyle::default();
                style.color = (!m.is_active()).then(|| "gray".to_owned());
                style.hover = hover(tip);
                let mut name = Text::literal(m.title.clone()).with_style(style);
                if i + 1 != group.len() {
                    name = name.append(styled(", ", Some("gray"), false));
                }
                line = line.append(name);
            }
            chat::send_text(host, "", Some((category.name(), "light_purple")), line);
        }
        Ok(())
    })
});

/// The value a setting has, or the change to it: `title`d messages from a module or the config.
fn tell_setting(settings: &Settings, c: &Ctx) -> Result<Option<String>, String> {
    let s = args::setting(settings, c.str("setting"))?;
    Ok(Some(format!("Setting (highlight){}(default) is (highlight){}(default).", s.title(), text::show(&*s))))
}
fn change_setting(settings: &Settings, c: &Ctx) -> Result<Option<String>, String> {
    let s = args::setting(settings, c.str("setting"))?;
    let value = c.str("value");
    Ok(s.parse(value).then(|| format!("Setting (highlight){}(default) changed to (highlight){value}(default).", s.title())))
}
fn of_config(host: Host, c: &Ctx, f: fn(&Settings, &Ctx) -> Result<Option<String>, String>) -> Run {
    if let Some(message) = f(&config::get().settings, c)? {
        chat::info_prefix(host, "Config", &message);
    }
    Ok(())
}
fn of_module(host: Host, c: &Ctx, f: fn(&Settings, &Ctx) -> Result<Option<String>, String>) -> Run {
    let m = module(c)?;
    if let Some(message) = f(&m.settings, c)? {
        m.info(host, &message);
    }
    Ok(())
}

const SETTINGS: Command = Command::new("settings", "Allows you to view and change module settings.", &["s"], |b| {
    b.then(lit("hud").executes(|_, _| {
        gui::later(|host| gui::open(host, Page::Tab(Tab::Hud)));
        Ok(())
    }))
    .then(
        lit("config")
            .executes(|_, _| {
                gui::later(|host| gui::open(host, Page::Tab(Tab::Config)));
                Ok(())
            })
            .then(
                arg("setting", Ty::Custom(&args::CONFIG_SETTING))
                    .executes(|c, host| of_config(host, c, tell_setting))
                    .then(arg("value", Ty::Custom(&args::CONFIG_VALUE)).executes(|c, host| of_config(host, c, change_setting))),
            ),
    )
    .then(
        arg("module", Ty::Custom(&args::MODULE))
            .executes(|c, _| {
                let m = module(c)?;
                gui::later(move |host| gui::open(host, Page::Module(m)));
                Ok(())
            })
            .then(
                arg("setting", Ty::Custom(&args::SETTING))
                    .executes(|c, host| of_module(host, c, tell_setting))
                    .then(arg("value", Ty::Custom(&args::VALUE)).executes(|c, host| of_module(host, c, change_setting))),
            ),
    )
});

const RESET: Command = Command::new("reset", "Resets specified settings.", &[], |b| {
    b.then(
        lit("settings")
            .then(arg("module", Ty::Custom(&args::MODULE)).executes(|c, host| {
                let m = module(c)?;
                m.settings.reset();
                m.info(host, "Reset all settings.");
                Ok(())
            }))
            .then(lit("all").executes(|_, host| {
                modules::all().iter().for_each(|m| m.settings.reset());
                chat::info_prefix(host, "Modules", "Reset all module settings");
                Ok(())
            })),
    )
    .then(lit("gui").executes(|_, host| {
        let theme = gui::theme::get();
        theme.windows.borrow_mut().clear();
        theme.settings.reset();
        chat::info(host, "Reset all GUI settings.");
        Ok(())
    }))
    .then(
        lit("bind")
            .then(arg("module", Ty::Custom(&args::MODULE)).executes(|c, host| {
                let m = module(c)?;
                *m.keybind.borrow_mut() = Keybind::none();
                m.info(host, "Reset bind.");
                Ok(())
            }))
            .then(lit("all").executes(|_, host| {
                modules::all().iter().for_each(|m| *m.keybind.borrow_mut() = Keybind::none());
                chat::info_prefix(host, "Modules", "Reset all binds.");
                Ok(())
            })),
    )
    .then(lit("hud").executes(|_, host| {
        hud::get().reset_to_default_elements();
        chat::info_prefix(host, "HUD", "Reset all elements.");
        Ok(())
    }))
});

/// `ChatUtils.sendMsg(friend.hashCode(), GRAY, ..)`
fn friend_message(host: Host, name: &str, message: &str) {
    chat::send_msg(host, &format!("friend:{name}"), None, "gray", message);
}

const FRIENDS: Command = Command::new("friends", "Manages friends.", &[], |b| {
    b.then(lit("add").then(arg("player", Ty::Custom(&args::LISTED)).executes(|c, host| {
        let name = c.str("player");
        let Some(p) = args::listed(name) else { return Err(format!("Player list entry with name {name} doesn't exist.")) };
        if friends::add_with_id(&p.name, Some(p.uuid)) {
            friend_message(host, &p.name, &format!("Added (highlight){} (default)to friends.", p.name));
        } else {
            FRIENDS.error(host, "Already friends with that player.");
        }
        Ok(())
    })))
    .then(lit("remove").then(arg("friend", Ty::Custom(&args::FRIEND)).executes(|c, host| {
        let name = c.str("friend");
        let Some(friend) = friends::all().into_iter().find(|f| crate::utils::same_name(&f.name, name)) else {
            FRIENDS.error(host, "Not friends with that player.");
            return Ok(());
        };
        friends::remove(&friend.name);
        friend_message(host, &friend.name, &format!("Removed (highlight){} (default)from friends.", friend.name));
        Ok(())
    })))
    .then(lit("list").executes(|_, host| {
        let all = friends::all();
        FRIENDS.info(host, &format!("--- Friends ((highlight){}(default)) ---", all.len()));
        all.iter().for_each(|f| chat::info(host, &format!("(highlight){}", f.name)));
        Ok(())
    }))
});

/// `ScheduledMacro`
struct Scheduled {
    delay: i32,
    run: Rc<macros::Macro>,
}
#[derive(Default)]
struct Schedule {
    queue: Vec<Scheduled>,
    running: Vec<Scheduled>,
}
thread_local! {
    static SCHEDULE: RefCell<Schedule> = RefCell::default();
}

fn macro_arg(c: &Ctx) -> Result<Rc<macros::Macro>, String> {
    let name = c.str("macro");
    macro_named(name).ok_or_else(|| format!("Macro with name {name} doesn't exist."))
}
fn schedule(c: &Ctx, delay: i32) -> Run {
    let run = macro_arg(c)?;
    SCHEDULE.with_borrow_mut(|s| s.queue.push(Scheduled { delay, run }));
    Ok(())
}

const MACRO: Command = Command::new("macro", "Allows you to execute macros.", &[], |b| {
    b.then(
        lit("clear")
            .executes(|_, host| {
                if SCHEDULE.with_borrow(|s| s.queue.is_empty() && s.running.is_empty()) {
                    MACRO.error(host, "No macros are currently scheduled.");
                    return Ok(());
                }
                SCHEDULE.take();
                MACRO.info(host, "Cleared all scheduled macros.");
                Ok(())
            })
            .then(arg("macro", Ty::Custom(&args::MACRO)).executes(|c, host| {
                let m = macro_arg(c)?;
                let cleared = SCHEDULE.with_borrow_mut(|s| {
                    let before = s.queue.len() + s.running.len();
                    s.queue.retain(|x| !Rc::ptr_eq(&x.run, &m));
                    s.running.retain(|x| !Rc::ptr_eq(&x.run, &m));
                    before != s.queue.len() + s.running.len()
                });
                if cleared {
                    MACRO.info(host, "Cleared scheduled macro.");
                } else {
                    MACRO.error(host, "This macro is not currently scheduled.");
                }
                Ok(())
            })),
    )
    .then(
        arg("macro", Ty::Custom(&args::MACRO))
            .executes(|c, _| schedule(c, 0))
            .then(arg("delay", Ty::Time).executes(|c, _| schedule(c, c.int("delay")))),
    )
});

fn run_scheduled(host: Host) {
    let mut running = SCHEDULE.with_borrow_mut(|s| {
        let queued = std::mem::take(&mut s.queue);
        s.running.extend(queued);
        std::mem::take(&mut s.running)
    });
    running.retain(|m| {
        if m.delay > 0 {
            return true;
        }
        if host.local_player().is_some() {
            run_macro(host, &m.run);
        }
        false
    });
    running.iter_mut().for_each(|m| m.delay -= 1);
    // a macro's own `.macro` lands in the queue meanwhile
    SCHEDULE.with_borrow_mut(|s| s.running.splice(0..0, running).for_each(drop));
}

/// One of `.profiles`' three: does it, then says so.
fn on_profile(name: &'static str, done: &'static str, f: fn(&Rc<profiles::Profile>, &mut dyn ClientHost)) -> Node {
    lit(name).then(arg("profile", Ty::Custom(&args::PROFILE)).executes(move |c, host| {
        if let Some(p) = args::profile(c.str("profile")) {
            f(&p, host);
            PROFILES.info(host, &format!("{done} profile (highlight){}(default).", p.name.get()));
        }
        Ok(())
    }))
}

const PROFILES: Command = Command::new("profiles", "Loads and saves profiles.", &[], |b| {
    b.then(on_profile("load", "Loaded", |p, host| p.load(host)))
        .then(on_profile("save", "Saved", |p, _| p.save()))
        .then(on_profile("delete", "Deleted", |p, _| profiles::remove(p)))
});

fn waypoint_arg(c: &Ctx) -> Result<Rc<waypoints::Waypoint>, String> {
    let name = c.str("waypoint");
    args::waypoint(name).ok_or_else(|| format!("Waypoint with name '{name}' doesn't exist."))
}
fn add_waypoint(c: &Ctx, host: Host, with_coords: bool) -> Run {
    let Some(at) = crate::utils::player_entity(host).and_then(|p| p.position(host)) else { return Ok(()) };
    let pos = if with_coords { c.pos("pos") } else { [at[0].floor() as i32, at[1].floor() as i32 + 2, at[2].floor() as i32] };
    let w = waypoints::Waypoint::default();
    w.name.set(c.str("waypoint").to_owned());
    w.pos.set(pos);
    w.dimension.set(waypoints::dimension(&*host));
    let name = w.name.get();
    waypoints::add(Rc::new(w));
    WAYPOINT.info(host, &format!("Created waypoint with name: (highlight){name}(default)"));
    Ok(())
}

const WAYPOINT: Command = Command::new("waypoint", "Manages waypoints.", &["wp"], |b| {
    b.then(lit("list").executes(|_, host| {
        let all = waypoints::all();
        if all.is_empty() {
            WAYPOINT.error(host, "No created waypoints.");
            return Ok(());
        }
        WAYPOINT.info(host, "§fCreated Waypoints:");
        for w in all {
            let [x, _, z] = w.pos.get();
            let line = format!(
                "Name: (highlight)'{}'(default), Dimension: (highlight){}(default), Pos: (highlight)X: {x} Z: {z}(default)",
                w.name.get(),
                w.dimension.get().text()
            );
            WAYPOINT.info(host, &line);
        }
        Ok(())
    }))
    .then(lit("get").then(arg("waypoint", Ty::Custom(&args::WAYPOINT)).executes(|c, host| {
        let w = waypoint_arg(c)?;
        let [x, y, z] = w.pos.get();
        WAYPOINT.info(host, &format!("Name: §f{}", w.name.get()));
        WAYPOINT.info(host, &format!("Actual Dimension: §f{}", w.dimension.get().text()));
        WAYPOINT.info(host, &format!("Position: §fX: {x}, Y: {y}, Z: {z}"));
        WAYPOINT.info(host, &format!("Visible: {}", if w.visible.get() { "§aTrue" } else { "§cFalse" }));
        Ok(())
    })))
    .then(
        lit("add")
            .then(arg("pos", Ty::BlockPos).then(arg("waypoint", Ty::Greedy).executes(|c, host| add_waypoint(c, host, true))))
            .then(arg("waypoint", Ty::Greedy).executes(|c, host| add_waypoint(c, host, false))),
    )
    .then(lit("delete").then(arg("waypoint", Ty::Custom(&args::WAYPOINT)).executes(|c, host| {
        let w = waypoint_arg(c)?;
        WAYPOINT.info(host, &format!("The waypoint (highlight)'{}'(default) has been deleted.", w.name.get()));
        waypoints::remove(&w);
        Ok(())
    })))
    .then(lit("toggle").then(arg("waypoint", Ty::Custom(&args::WAYPOINT)).executes(|c, _| {
        let w = waypoint_arg(c)?;
        w.visible.set(!w.visible.get());
        waypoints::save();
        Ok(())
    })))
});

const RELOAD: Command = Command::new("reload", "Reloads many systems.", &[], |b| {
    b.executes(|_, host| {
        RELOAD.warning(host, "Reloading systems, this may take a while.");
        crate::systems::load(host);
        waypoints::leave();
        waypoints::sync(&*host);
        for f in friends::all() {
            friends::update_info(host, &f.name);
        }
        Ok(())
    })
});

pub fn tick_post(host: Host) {
    run_scheduled(host);
}

/// `Macros.get(name)`
pub(super) fn macro_named(name: &str) -> Option<Rc<macros::Macro>> {
    macros::all().into_iter().find(|m| crate::utils::same_name(&m.name.get(), name))
}
/// `Macro.onAction`; to be replaced by `Macro::run` once that is public.
fn run_macro(host: &mut dyn ClientHost, m: &macros::Macro) {
    use crate::starscript::meteor;
    for message in m.messages.get() {
        let Some(script) = meteor::compile(&message, "Macro") else { continue };
        if let Some(message) = meteor::run(&*host, &script, "Macro") {
            crate::chat::send_player_msg(host, &message, false);
        }
    }
}
