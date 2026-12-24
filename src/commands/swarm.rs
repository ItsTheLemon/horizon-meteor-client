//! `commands.commands.SwarmCommand`
use super::{Command, Ctx, Node, Run, Ty, arg, args, lit};
use crate::modules::misc::swarm::{self, Mode, Swarm, SwarmWorker};
use crate::{chat, modules, pathing, utils};
use mod_api::text::TextStyle;
use mod_api::{ClientHost, Text};
use std::cell::RefCell;
use std::rc::Rc;

pub static COMMANDS: &[Command] = &[SWARM];

thread_local! {
    static PENDING: RefCell<Option<(String, u16)>> = const { RefCell::new(None) };
}

fn active() -> Result<Rc<Swarm>, String> {
    let not_active = || "The swarm module must be active to use this command.".to_owned();
    swarm::get().filter(|_| modules::is_active("swarm")).ok_or_else(not_active)
}

/// A host passes the command on as it was typed; a worker does it.
fn ordered(work: impl Fn(&Ctx, &mut dyn ClientHost, &SwarmWorker) -> Run + 'static) -> impl Fn(&Ctx, &mut dyn ClientHost) -> Run {
    move |c, host| {
        let swarm = active()?;
        if let Some(h) = swarm.as_host() {
            h.send_message(&c.input);
        } else if let Some(w) = swarm.as_worker() {
            work(c, host, &w)?;
        }
        Ok(())
    }
}

const SWARM: Command = Command::new("swarm", "Sends commands to connected swarm workers.", &[], |b| {
    b.then(lit("disconnect").executes(|_, _| {
        active()?.close();
        Ok(())
    }))
    .then(join())
    .then(lit("connections").executes(connections))
    .then(
        lit("follow")
            .executes(|c, host| {
                let swarm = active()?;
                if let Some(h) = swarm.as_host() {
                    let me = crate::utils::me(host).and_then(|p| p.name(&*host)).unwrap_or_default();
                    h.send_message(&format!("{} {me}", c.input));
                } else if swarm.as_worker().is_some() {
                    SWARM.error(host, "The follow host command must be used by the host.");
                }
                Ok(())
            })
            .then(arg("player", Ty::Custom(&args::PLAYER)).executes(ordered(|c, host, _| {
                if let Some(name) = args::player(c.str("player")).and_then(|p| p.name(&*host)) {
                    pathing::follow_player(host, &name);
                }
                Ok(())
            }))),
    )
    .then(lit("goto").then(arg("x", Ty::Int(i32::MIN, i32::MAX)).then(
        arg("z", Ty::Int(i32::MIN, i32::MAX)).executes(ordered(|c, host, _| {
            pathing::move_to(host, [c.int("x"), 0, c.int("z")], true);
            Ok(())
        })),
    )))
    .then(infinity_miner())
    .then(lit("mine").then(arg("block", Ty::Block).executes(ordered(|c, _, worker| {
        worker.target.replace(Some(c.str("block").to_owned()));
        Ok(())
    }))))
    .then(
        lit("toggle").then(
            arg("module", Ty::Custom(&args::MODULE))
                .executes(ordered(|c, host, _| {
                    modules::toggle(&super::systems::module(c)?, host);
                    Ok(())
                }))
                .then(lit("on").executes(ordered(|c, host, _| {
                    super::systems::set_active(&super::systems::module(c)?, host, true);
                    Ok(())
                })))
                .then(lit("off").executes(ordered(|c, host, _| {
                    super::systems::set_active(&super::systems::module(c)?, host, false);
                    Ok(())
                }))),
        ),
    )
    .then(
        lit("scatter")
            .executes(ordered(|_, host, _| {
                scatter(host, 100);
                Ok(())
            }))
            .then(arg("radius", Ty::Int(i32::MIN, i32::MAX)).executes(ordered(|c, host, _| {
                scatter(host, c.int("radius"));
                Ok(())
            }))),
    )
    .then(lit("stop").executes(ordered(|_, host, _| {
        pathing::stop(host);
        Ok(())
    })))
    .then(lit("exec").then(arg("command", Ty::Greedy).executes(ordered(|c, host, _| {
        chat::send_player_msg(host, c.str("command"), true);
        Ok(())
    }))))
});

fn join() -> Node {
    lit("join")
        .then(arg("ip", Ty::Quoted).then(arg("port", Ty::Int(0, 65535)).executes(|c, host| {
            let (ip, port) = (c.str("ip").to_owned(), c.int("port") as u16);
            SWARM.info(host, &format!("Are you sure you want to connect to '{ip}:{port}'?"));
            PENDING.set(Some((ip, port)));
            let mut style = TextStyle::default();
            style.underlined = Some(true);
            style.color = Some("green".to_owned());
            style.click = Some(chat::command_click(".swarm join confirm"));
            SWARM.info_text(host, Text::literal("Click here to confirm").with_style(style));
            Ok(())
        })))
        .then(lit("confirm").executes(|_, host| {
            let Some((ip, port)) = PENDING.with_borrow(Clone::clone) else {
                SWARM.error(host, "No pending swarm connections.");
                return Ok(());
            };
            let (Some(swarm), Some(module)) = (swarm::get(), modules::get("swarm")) else { return Ok(()) };
            modules::enable(&module, host);
            swarm.close();
            swarm.mode.set(Mode::Worker);
            let worker = Rc::new(SwarmWorker::new(host, &ip, port));
            swarm.worker.replace(Some(worker.clone()));
            PENDING.set(None);
            if let Some(connection) = worker.connection() {
                SWARM.info(host, &format!("Connected to (highlight){connection}."));
            } else {
                SWARM.error(host, "Error connecting to swarm host.");
                swarm.close();
                modules::toggle(&module, host);
            }
            Ok(())
        }))
}

fn connections(_: &Ctx, host: &mut dyn ClientHost) -> Run {
    let swarm = active()?;
    if let Some(h) = swarm.as_host() {
        let all = h.connections();
        if all.is_empty() {
            SWARM.warning(host, "No active connections");
            return Ok(());
        }
        let (count, most) = (all.len(), h.most());
        chat::info(host, &format!("--- Swarm Connections (highlight)({count}/{most})(default) ---"));
        for (i, connection) in all.iter().enumerate() {
            chat::info(host, &format!("(highlight)Worker {i}(default): {}.", connection.connection()));
        }
    } else if let Some(connection) = swarm.as_worker().and_then(|w| w.connection()) {
        SWARM.info(host, &format!("Connected to (highlight){connection}"));
    }
    Ok(())
}

fn infinity_miner() -> Node {
    fn set(setting: &str, value: &str) {
        if let Some(s) = modules::get("infinity-miner").and_then(|m| m.settings.get(setting)) {
            s.parse(value);
        }
    }
    fn run(host: &mut dyn ClientHost) {
        if let Some(m) = modules::get("infinity-miner") {
            super::systems::set_active(&m, host, false);
            super::systems::set_active(&m, host, true);
        }
    }
    lit("infinity-miner")
        .executes(ordered(|_, host, _| {
            run(host);
            Ok(())
        }))
        .then(
            arg("target", Ty::Block)
                .executes(ordered(|c, host, _| {
                    set("target-blocks", c.str("target"));
                    run(host);
                    Ok(())
                }))
                .then(arg("repair", Ty::Block).executes(ordered(|c, host, _| {
                    set("target-blocks", c.str("target"));
                    set("repair-blocks", c.str("repair"));
                    run(host);
                    Ok(())
                }))),
        )
        .then(lit("logout").then(arg("logout", Ty::Bool).executes(ordered(|c, _, _| {
            set("log-out", &c.bool("logout").to_string());
            Ok(())
        }))))
        .then(lit("walkhome").then(arg("walkhome", Ty::Bool).executes(ordered(|c, _, _| {
            set("walk-home", &c.bool("walkhome").to_string());
            Ok(())
        }))))
}

fn scatter(host: &dyn ClientHost, radius: i32) {
    let a = utils::random() * 2.0 * std::f64::consts::PI;
    let r = f64::from(radius) * utils::random().sqrt();
    let [x, _, z] = crate::player::position(host).into();
    pathing::stop(host);
    pathing::move_to(host, [(x + r * a.cos()) as i32, 0, (z + r * a.sin()) as i32], true);
}
