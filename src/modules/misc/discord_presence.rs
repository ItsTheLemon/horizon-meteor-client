//! `systems.modules.misc.DiscordPresence`
use super::discord_ipc::{self as ipc, RichPresence};
use crate::gui::controls::button;
use crate::gui::widget::{Container, VList};
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, int, strings};
use crate::starscript::{Script, meteor};
use crate::utils;
use mod_api::ClientHost;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

crate::meteor_enum!(pub enum SelectMode { Random => "Random", Sequential => "Sequential" });

const CALLER: &str = "DiscordPresence";

/// One of the two lines.
struct Line {
    update_delay: Setting<i32>,
    select_mode: Setting<SelectMode>,
    strings: Setting<Vec<String>>,
    scripts: Rc<RefCell<Vec<Rc<Script>>>>,
    ticks: i32,
    i: usize,
}

struct DiscordPresence {
    lines: [Line; 2],
    rpc: RichPresence,
    /// `SmallImage`: MineGame, or the snail.
    mine_game: bool,
    ticks: i32,
    force_update: Rc<Cell<bool>>,
    last_was_in_main_menu: bool,
    /// For `OpenScreenEvent`.
    screen: Option<String>,
}

thread_local! {
    /// The last world was joined through a server's address.
    static CONNECTING: Cell<bool> = const { Cell::new(false) };
}
pub fn connecting() {
    CONNECTING.set(true);
}

pub fn register() {
    let mut info = Info::new(Category::Misc, "discord-presence", "Displays Meteor as your presence on Discord.");
    info.run_in_main_menu = true;
    crate::modules::add(info, DiscordPresence::new);
}

fn recompile(messages: &[String], scripts: &RefCell<Vec<Rc<Script>>>, force_update: &Cell<bool>) {
    scripts.replace(messages.iter().filter_map(|m| meteor::compile(m, CALLER)).collect());
    force_update.set(true);
}

impl Line {
    /// The line's new text, and whether it was time for one.
    fn next(&mut self, host: &dyn ClientHost, force: bool) -> (Option<String>, bool) {
        if self.ticks < self.update_delay.get() && !force {
            self.ticks += 1;
            return (None, false);
        }
        self.ticks = 0;
        let scripts = self.scripts.borrow();
        if scripts.is_empty() {
            return (None, true);
        }
        let mut i = utils::random_int(0, scripts.len() as i32) as usize;
        if self.select_mode.get() == SelectMode::Sequential {
            if self.i >= scripts.len() {
                self.i = 0;
            }
            i = self.i;
            self.i += 1;
        }
        (meteor::run(host, &scripts[i], CALLER), true)
    }
}

impl DiscordPresence {
    fn new(settings: &Settings) -> Self {
        let force_update = Rc::new(Cell::new(false));
        let changed = |scripts: &Rc<RefCell<Vec<Rc<Script>>>>| {
            let (scripts, force_update) = (scripts.clone(), force_update.clone());
            move |messages: &Vec<String>| recompile(messages, &scripts, &force_update)
        };

        let sg = settings.group("Line 1");
        let scripts = Rc::default();
        let line1 = Line {
            strings: sg.add(
                strings("line-1-messages", "Messages used for the first line.", &["{player}", "{server}"])
                    .on_changed(changed(&scripts))
                    .starscript(),
            ),
            update_delay: sg.add(
                int("line-1-update-delay", "How fast to update the first line in ticks.", 200).min(10).slider(10, 200),
            ),
            select_mode: sg.add(SelectMode::setting(
                "line-1-select-mode",
                "How to select messages for the first line.",
                SelectMode::Sequential,
            )),
            scripts,
            ticks: 0,
            i: 0,
        };

        let sg = settings.group("Line 2");
        let scripts = Rc::default();
        let line2 = Line {
            strings: sg.add(
                strings(
                    "line-2-messages",
                    "Messages used for the second line.",
                    &[
                        "Meteor on Crack!",
                        "{round(server.tps, 1)} TPS",
                        "Playing on {server.difficulty} difficulty.",
                        "{server.player_count} Players online",
                    ],
                )
                .on_changed(changed(&scripts))
                .starscript(),
            ),
            update_delay: sg.add(
                int("line-2-update-delay", "How fast to update the second line in ticks.", 60).min(10).slider(10, 200),
            ),
            select_mode: sg.add(SelectMode::setting(
                "line-2-select-mode",
                "How to select messages for the second line.",
                SelectMode::Sequential,
            )),
            scripts,
            ticks: 0,
            i: 0,
        };

        DiscordPresence {
            lines: [line1, line2],
            rpc: RichPresence::default(),
            mine_game: false,
            ticks: 0,
            force_update,
            last_was_in_main_menu: false,
            screen: None,
        }
    }
}

/// What the main menu's screen says.
fn doing(host: &dyn ClientHost, screen: Option<&str>) -> &'static str {
    match screen {
        // Horizon's loading and connecting screens are none of its screens
        None if CONNECTING.get() => "Connecting to server",
        None => "Loading world",
        Some("title") => "Looking at title screen",
        Some("world_select") => "Selecting world",
        Some("world_create") => "Creating world",
        Some("world_edit") => "Editing world",
        Some("multiplayer") => "Selecting server",
        Some("add_server" | "edit_server") => "Adding server",
        Some("direct_connect") => "Connecting to server",
        Some("mod") if host.mod_screen() == Some(crate::ID) => "Browsing Meteor's GUI",
        Some("options") => "Changing options",
        Some("win") => "Reading credits",
        Some("realms") => "Browsing Realms",
        _ => "In main menu",
    }
}

impl Behaviour for DiscordPresence {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        ipc::start(835_240_968_533_049_424);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        self.rpc.start = Some(now.map_or(0, |d| d.as_secs() as i64));
        let (version, build) = meteor::VERSION.split_once(' ').unwrap_or((meteor::VERSION, ""));
        let mut large_text = format!("Meteor Client {version}");
        if !build.is_empty() {
            large_text += &format!(" Build: {build}");
        }
        self.rpc.large_image = Some(("meteor_client".to_owned(), large_text));
        self.mine_game = false;
        for line in &mut self.lines {
            line.strings.with(|m| recompile(m, &line.scripts, &self.force_update));
            line.ticks = 0;
            line.i = 0;
        }
        self.ticks = 0;
        self.last_was_in_main_menu = false;
    }

    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        ipc::stop();
    }

    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let playing = host.local_player().is_some();
        let screen = crate::screen_id(host);
        if self.screen != screen {
            // onOpenScreen
            if !playing {
                self.last_was_in_main_menu = false;
            }
            self.screen.clone_from(&screen);
        }
        if playing || screen.is_some() {
            CONNECTING.set(false);
        }
        let force = self.force_update.get();
        let mut update = false;

        // Image
        if self.ticks >= 200 || force {
            self.mine_game = !self.mine_game;
            let (key, text) = if self.mine_game { ("minegame", "MineGame159") } else { ("seasnail", "seasnail8169") };
            self.rpc.small_image = Some((key.to_owned(), text.to_owned()));
            update = true;
            self.ticks = 0;
        } else {
            self.ticks += 1;
        }

        if playing {
            let [line1, line2] = &mut self.lines;
            let (details, due) = line1.next(&*host, force);
            self.rpc.details = details.or(self.rpc.details.take());
            update |= due;
            let (state, due) = line2.next(&*host, force);
            self.rpc.state = state.or(self.rpc.state.take());
            update |= due;
        } else if !self.last_was_in_main_menu {
            self.rpc.details = Some(format!("Meteor Client {}", meteor::VERSION));
            self.rpc.state = Some(doing(&*host, screen.as_deref()).to_owned());
            update = true;
        }

        if update {
            ipc::set_activity(&self.rpc);
        }
        self.force_update.set(false);
        self.last_was_in_main_menu = !playing;
    }

    fn widget(&self) -> Option<VList> {
        let mut list = VList::default();
        list.add(button("Open documentation.", |_, _| {
            let url = "https://github.com/MeteorDevelopment/meteor-client/wiki/Starscript";
            let _ = std::process::Command::new("/usr/bin/open").arg(url).spawn();
        }));
        Some(list)
    }
}
