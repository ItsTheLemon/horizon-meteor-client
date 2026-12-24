//! Commands that tell something: help, commands and server.
use super::systems::{hover, styled};
use super::{Command, Run, Ty, all, arg, args, get, lit, prefix, tree};
use crate::settings::name_to_title;
use crate::{chat, client as game, tick_rate};
use mod_api::text::{TextClick, TextStyle};
use mod_api::{ClientHost, Text};
use std::cell::RefCell;

pub static COMMANDS: &[Command] = &[HELP, LIST, SERVER];

type Host<'a> = &'a mut dyn ClientHost;

const HELP: Command = Command::new("help", "Shows you what a command does.", &[], |b| {
    b.then(arg("command", Ty::Custom(&args::COMMAND)).executes(|c, host| {
        if let Some(command) = get(c.str("command")) {
            show_help(host, command);
        }
        Ok(())
    }))
    .executes(|_, host| {
        show_help(host, &HELP);
        Ok(())
    })
});

fn show_help(host: Host, c: &Command) {
    let part = |t: String, color: &str| styled(t, Some(color), false);
    let mut line = Text::literal("")
        .append(part("Help for ".into(), "gray").append(part(c.name.into(), "yellow")))
        .append(Text::literal("\n "))
        .append(part("Description: ".into(), "gray").append(part(c.description.into(), "white")));
    if !c.aliases.is_empty() {
        line = line
            .append(Text::literal("\n "))
            .append(part("Aliases: ".into(), "gray"))
            .append(part(c.aliases.join(", "), "aqua"));
    }
    let usages = tree().map_or_else(Vec::new, |t| game::command_usage(&*t, c.name));
    let mut text = Text::literal("");
    for usage in &usages {
        text = text.append(part(format!("\n {} ", c.text()), "green")).append(part(usage.clone(), "green"));
    }
    if usages.is_empty() {
        text = text.append(part(format!("\n {}", c.text()), "green"));
    }
    line = line.append(part("\n Usage:".into(), "gray").append(text));
    chat::send_text(host, "", None, line);
}

const LIST: Command = Command::new("commands", "List of all commands.", &["help"], |b| {
    b.executes(|_, host| {
        let all = all();
        chat::info(host, &format!("--- Commands ((highlight){}(default)) ---", all.len()));
        let mut line = Text::literal("");
        for (i, c) in all.iter().enumerate() {
            line = line.append(command_text(c, i + 1 == all.len()));
        }
        chat::send_text(host, "", None, line);
        Ok(())
    })
});

fn command_text(c: &Command, last: bool) -> Text {
    let prefix = prefix();
    let names: Vec<String> = std::iter::once(&c.name).chain(c.aliases).map(|n| format!("{prefix}{n}")).collect();
    let tip = Text::literal("")
        .append(styled(c.title(), Some("blue"), true))
        .append(Text::literal("\n"))
        .append(styled(names.join(", "), Some("gray"), false))
        .append(Text::literal("\n\n"))
        .append(styled(c.description, Some("white"), false));
    let mut style = TextStyle::default();
    style.hover = hover(tip);
    style.click = Some(TextClick::SuggestCommand(format!("{prefix}{}", c.name)));
    let text = Text::literal(name_to_title(c.name)).with_style(style);
    if last { text } else { text.append(styled(", ", Some("gray"), false)) }
}

const ANTICHEATS: [&str; 25] = [
    "nocheatplus",
    "negativity",
    "warden",
    "horizon",
    "illegalstack",
    "coreprotect",
    "exploitsx",
    "vulcan",
    "abc",
    "spartan",
    "kauri",
    "anticheatreloaded",
    "witherac",
    "godseye",
    "matrix",
    "wraith",
    "antixrayheuristics",
    "grimac",
    "themis",
    "foxaddition",
    "guardianac",
    "ggintegrity",
    "lightanticheat",
    "anarchyexploitfixes",
    "polar",
];
/// Aliases for `bukkit:version`.
const VERSION_ALIASES: [&str; 6] = ["version", "ver", "about", "bukkit:version", "bukkit:ver", "bukkit:about"];

#[derive(Default)]
struct Server {
    alias: Option<String>,
    ticks: i32,
    /// Waiting for the answer to a completion of `alias`.
    tick: bool,
    plugins: Vec<String>,
    command_tree_plugins: Vec<String>,
    /// The answer, taken by the next tick.
    answer: Option<Vec<String>>,
    /// `ServerData.motd` as the server sent it on joining.
    motd: Option<String>,
}
thread_local! {
    static STATE: RefCell<Server> = RefCell::default();
}

const SERVER: Command = Command::new("server", "Prints server information", &[], |b| {
    b.executes(|_, host| basic_info(host))
        .then(lit("info").executes(|_, host| basic_info(host)))
        .then(lit("plugins").executes(|_, host| {
            let alias = STATE.with_borrow_mut(|s| {
                let found = s.command_tree_plugins.clone();
                s.plugins.extend(found);
                s.alias.clone()
            });
            match alias {
                Some(alias) => {
                    let id = (std::time::SystemTime::UNIX_EPOCH.elapsed().map_or(0, |t| t.subsec_nanos()) / 1000 % 200) as i32;
                    game::ask_suggestions(id, &format!("{alias} "));
                    STATE.with_borrow_mut(|s| s.tick = true);
                }
                None => print_plugins(host),
            }
            Ok(())
        }))
        .then(lit("tps").executes(|_, host| {
            let tps = tick_rate::get();
            let color = if tps > 17.0 {
                "§a"
            } else if tps > 12.0 {
                "§e"
            } else {
                "§c"
            };
            SERVER.info(host, &format!("Current TPS: {color}{}(default).", crate::utils::fixed(f64::from(tps), 2)));
            Ok(())
        }))
});

/// `ServerAddress.parseString(ip).getPort()`
fn port(address: &str) -> u16 {
    let port = match address.strip_prefix('[') {
        Some(v6) => v6.split_once("]:").map(|(_, p)| p),
        // more than one colon: an address without a port
        None => address.split_once(':').map(|(_, p)| p).filter(|p| !p.contains(':')),
    };
    port.and_then(|p| p.parse().ok()).unwrap_or(25565)
}

fn copied(text: String, copy: &str) -> Text {
    let mut style = TextStyle::default();
    style.click = Some(TextClick::CopyToClipboard(copy.to_owned()));
    style.hover = hover(Text::literal("Copy to clipboard"));
    Text::literal(text).with_style(style)
}

fn basic_info(host: Host) -> Run {
    let Some(server) = host.client_session().client_server() else {
        SERVER.info(host, "Couldn't obtain any server information.");
        return Ok(());
    };
    if server.integrated_local {
        SERVER.info(host, "Singleplayer");
        SERVER.info(host, &format!("Version: {}", game::server_state().unwrap_or_default().version));
        return Ok(());
    }
    let Some(ip) = server.address else {
        SERVER.info(host, "Couldn't obtain any server information.");
        return Ok(());
    };
    // InetAddress.getByName(ip): an address with a port is no host name
    let ipv4 = if ip.contains(':') {
        None
    } else {
        std::net::ToSocketAddrs::to_socket_addrs(&(ip.as_str(), 0)).ok().and_then(|a| {
            let all: Vec<_> = a.collect();
            all.iter().find(|a| a.is_ipv4()).or(all.first()).map(|a| a.ip().to_string())
        })
    };
    let mut text = copied(format!("§7{ip}"), &ip);
    if let Some(ipv4) = ipv4 {
        text = text.append(copied(format!("§7 ({ipv4})"), &ipv4));
    }
    SERVER.info_text(host, Text::literal("§7IP: ").append(text));
    let state = game::server_state().unwrap_or_default();
    let brand = host.client_session().client_server_brand().unwrap_or_else(|| "unknown".to_owned());
    let motd = STATE.with_borrow(|s| s.motd.clone()).or(state.motd).unwrap_or_else(|| "unknown".to_owned());
    let difficulty: &str = ["peaceful", "easy", "normal", "hard"][usize::from(state.difficulty.min(3))];
    let key = format!("options.difficulty.{difficulty}");
    let difficulty = host.translate(&key).unwrap_or(key);
    let level = crate::permission();
    let title = ["No Perms", "Moderator", "Gamemaster", "Admin", "Owner"][level.clamp(0, 4) as usize];
    for line in [
        format!("Port: {}", port(&ip)),
        format!("Type: {brand}"),
        format!("Motd: {motd}"),
        format!("Version: {}", state.version),
        format!("Protocol version: {}", state.protocol),
        format!("Difficulty: {difficulty} (Local: {})", crate::utils::fixed(f64::from(state.local_difficulty), 2)),
        format!("Day: {}", state.clock / 24000),
        format!("Permission level: {} ({title})", level.clamp(0, 4)),
    ] {
        SERVER.info(host, &line);
    }
    Ok(())
}

fn print_plugins(host: Host) {
    let mut plugins = STATE.with_borrow_mut(|s| {
        s.tick = false;
        s.ticks = 0;
        std::mem::take(&mut s.plugins)
    });
    plugins.sort_by_key(|p| p.to_lowercase());
    if plugins.is_empty() {
        SERVER.error(host, "No plugins found.");
    } else {
        let names: Vec<String> = plugins.iter().map(|p| format_name(p)).collect();
        SERVER.info(host, &format!("Plugins ({}): {} ", names.len(), names.join(", ")));
    }
}

fn format_name(name: &str) -> String {
    let low = name.to_lowercase();
    if ANTICHEATS.contains(&low.as_str()) || ["exploit", "cheat", "illegal"].iter().any(|w| low.contains(w)) {
        format!("§c{name}(default)")
    } else {
        format!("(highlight){name}(default)")
    }
}

/// `ClientboundCommandsPacket`: the names under its root.
pub fn command_tree<'a>(names: impl Iterator<Item = &'a str>) {
    STATE.with_borrow_mut(|s| {
        s.command_tree_plugins.clear();
        s.alias = None;
        for name in names {
            if let Some((space, _)) = name.split_once(':')
                && !s.command_tree_plugins.iter().any(|p| p == space)
            {
                s.command_tree_plugins.push(space.to_owned());
            }
            if s.alias.is_none() && VERSION_ALIASES.contains(&name) {
                s.alias = Some(name.to_owned());
            }
        }
    });
}

/// `ClientboundCommandSuggestionsPacket`
pub fn suggestions(names: Vec<String>) {
    STATE.with_borrow_mut(|s| {
        if s.tick {
            s.answer = Some(names);
        }
    });
}

/// `handleServerData`
pub fn server_data(motd: String) {
    STATE.with_borrow_mut(|s| s.motd = Some(motd));
}
pub fn game_left() {
    STATE.with_borrow_mut(|s| s.motd = None);
}

/// `PacketEvent.Send` of a `ServerboundCommandSuggestionPacket`: cancelled while waiting.
pub fn holds_suggestions() -> bool {
    STATE.with_borrow(|s| s.tick)
}

pub fn tick_post(host: Host) {
    if let Some(answer) = STATE.with_borrow_mut(|s| s.answer.take()) {
        if answer.is_empty() {
            SERVER.error(host, "An error occurred while trying to find plugins.");
        } else {
            STATE.with_borrow_mut(|s| {
                for name in answer {
                    if !s.plugins.contains(&name.to_lowercase()) {
                        s.plugins.push(name);
                    }
                }
            });
            print_plugins(host);
        }
    }
    let late = STATE.with_borrow_mut(|s| {
        s.ticks += i32::from(s.tick);
        s.tick && s.ticks >= 100
    });
    if late {
        print_plugins(host);
    }
}
