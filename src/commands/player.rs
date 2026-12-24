//! Commands acting on the player: movement, view, game mode, input and dropping.
use super::{Command, Ctx, Run, Ty, arg, args, lit};
use crate::{client as game, fakeplayer, inv, modules, player_ops, starscript, utils};
use mod_api::{ClientHost, Text};
use std::cell::{Cell, RefCell};

pub static COMMANDS: &[Command] =
    &[VCLIP, HCLIP, DISMOUNT, DISCONNECT, DAMAGE, DROP, SPECTATE, GAMEMODE, ROTATION, FOV, INPUT, SAY, WASP, FAKE_PLAYER];

type Host<'a> = &'a mut dyn ClientHost;

fn position(host: &dyn ClientHost) -> Option<[f64; 3]> {
    utils::player_entity(host)?.position(host)
}

const VCLIP: Command = Command::new("vclip", "Lets you clip through blocks vertically.", &[], |b| {
    b.then(arg("blocks", Ty::Double).executes(|c, host| {
        let blocks = c.double("blocks");
        // "PaperClip": Paper allows 10 blocks for each move packet of a tick, and 20 packets.
        let mut packets = (blocks / 10.0).abs().ceil() as i32;
        if packets > 20 {
            packets = 1;
        }
        if let Some([x, y, z]) = game::vehicle() {
            for _ in 0..packets - 1 {
                game::send_vehicle();
            }
            game::set_vehicle_position([x, y + blocks, z]);
            game::send_vehicle();
        } else if let Some([x, y, z]) = position(host) {
            for _ in 0..packets - 1 {
                game::send_status(host, true);
            }
            game::send_position(host, [x, y + blocks, z], true);
            game::set_position([x, y + blocks, z]);
        }
        Ok(())
    }))
});

/// `Mth.sin`: the table lookup.
fn mth_sin(v: f64) -> f64 {
    let i = (v * 10430.378350470453) as i64 & 65535;
    f64::from((i as f64 * std::f64::consts::PI * 2.0 / 65536.0).sin() as f32)
}
/// `Mth.cos`
fn mth_cos(v: f64) -> f64 {
    let i = (v * 10430.378350470453 + 16384.0) as i64 & 65535;
    f64::from((i as f64 * std::f64::consts::PI * 2.0 / 65536.0).sin() as f32)
}

const HCLIP: Command = Command::new("hclip", "Lets you clip through blocks horizontally.", &[], |b| {
    b.then(arg("blocks", Ty::Double).executes(|c, host| {
        let blocks = c.double("blocks");
        let yaw = host.local_rotation().map_or(0.0, |r| r[0]);
        // Vec3.directionFromRotation(0, yaw).normalize()
        let turn = f64::from(-yaw * 0.017_453_292 - std::f32::consts::PI);
        let (x, z) = (-mth_sin(turn), -mth_cos(turn));
        let length = (x * x + z * z).sqrt();
        let (dx, dz) = (x / length * blocks, z / length * blocks);
        if let Some([x, y, z]) = game::vehicle() {
            game::set_vehicle_position([x + dx, y, z + dz]);
        }
        if let Some([x, y, z]) = position(host) {
            game::set_position([x + dx, y, z + dz]);
        }
        Ok(())
    }))
});

const DISMOUNT: Command = Command::new("dismount", "Dismounts you from entity you are riding.", &[], |b| {
    b.executes(|_, _| {
        game::send_input(0x20);
        Ok(())
    })
});

const DISCONNECT: Command = Command::new("disconnect", "Disconnect from the server", &["dc"], |b| {
    b.executes(|_, host| {
        let _ = host.disconnect(Some(Text::literal("§7[§9DisconnectCommand§7] Disconnected by user.")));
        Ok(())
    })
    .then(arg("reason", Ty::Greedy).executes(|c, host| {
        let _ = host.disconnect(Some(Text::literal(c.str("reason"))));
        Ok(())
    }))
});

/// Toggles these modules off around `f`, as `damagePlayer` does.
fn without(names: [&str; 2], host: Host, f: impl FnOnce(&mut dyn ClientHost)) {
    let off: Vec<_> = names.iter().filter_map(|n| modules::get(n)).filter(|m| m.is_active()).collect();
    off.iter().for_each(|m| modules::toggle(m, host));
    f(host);
    off.iter().for_each(|m| modules::toggle(m, host));
}

const DAMAGE: Command = Command::new("damage", "Damages self", &["dmg"], |b| {
    b.then(arg("damage", Ty::Int(1, 7)).executes(|c, host| {
        let amount = f64::from(c.int("damage"));
        if game::invulnerable() {
            return Err("You are invulnerable.".to_owned());
        }
        without(["no-fall", "anti-hunger"], host, |host| {
            let Some([x, y, z]) = position(host) else { return };
            for _ in 0..80 {
                game::send_position(host, [x, y + amount + 2.1, z], false);
                game::send_position(host, [x, y + 0.05, z], false);
            }
            game::send_position(host, [x, y, z], true);
        });
        Ok(())
    }))
});

fn can_drop(host: &dyn ClientHost) -> Run {
    let spectator = host.local_player().and_then(|p| p.is_spectator(host)).unwrap_or(false);
    if spectator { Err("Can't drop items while in spectator.".to_owned()) } else { Ok(()) }
}
/// `getInventory().getContainerSize()`: the 36 slots, armor, off hand, body and saddle.
const CONTAINER_SIZE: i32 = 43;

fn drop_item(c: &Ctx, host: Host, mut amount: i32) -> Run {
    can_drop(host)?;
    let (id, _) = c.item("item");
    if id == "minecraft:air" {
        return Err("Could not find an item with that name!".to_owned());
    }
    for i in 0..CONTAINER_SIZE {
        if amount <= 0 {
            break;
        }
        let stack = inv::stack(host, i);
        if !inv::is(host, stack.as_ref(), &id) {
            continue;
        }
        let count = stack.map_or(0, |s| s.count() as i32);
        let drops = amount.min(count);
        if drops == count {
            inv::drop_slot(host, i, true);
        } else {
            (0..drops).for_each(|_| inv::drop_slot(host, i, false));
        }
        amount -= drops;
    }
    Ok(())
}
fn drop_slots(host: Host, slots: impl Iterator<Item = i32>) -> Run {
    can_drop(host)?;
    slots.for_each(|i| inv::drop_slot(host, i, true));
    Ok(())
}

const DROP: Command = Command::new("drop", "Automatically drops specified items.", &[], |b| {
    b.then(lit("hand").executes(|_, host| {
        can_drop(host)?;
        game::drop_held(true);
        Ok(())
    }))
    .then(lit("offhand").executes(|_, host| drop_slots(host, inv::OFFHAND..=inv::OFFHAND)))
    .then(lit("hotbar").executes(|_, host| drop_slots(host, 0..9)))
    .then(lit("inventory").executes(|_, host| drop_slots(host, 9..36)))
    .then(lit("all").executes(|_, host| {
        drop_slots(host, 0..CONTAINER_SIZE)?;
        if inv::off_hand(host).is_some() {
            inv::drop_slot(host, inv::OFFHAND, true);
        }
        Ok(())
    }))
    // feet, legs, chest, head
    .then(lit("armor").executes(|_, host| drop_slots(host, 36..40)))
    .then(
        arg("item", Ty::Item)
            .executes(|c, host| drop_item(c, host, i32::MAX))
            .then(arg("amount", Ty::Int(1, i32::MAX)).executes(|c, host| drop_item(c, host, c.int("amount")))),
    )
});

thread_local! {
    /// `shiftListener` is subscribed.
    static SPECTATING: Cell<bool> = const { Cell::new(false) };
}
fn view_self(host: Host) {
    if let Some(me) = utils::player_entity(host) {
        host.set_camera_entity(me);
    }
}

const SPECTATE: Command = Command::new("spectate", "Allows you to spectate nearby players", &[], |b| {
    b.then(lit("reset").executes(|_, host| {
        view_self(host);
        Ok(())
    }))
    .then(arg("player", Ty::Custom(&args::PLAYER)).executes(|c, host| {
        if let Some(player) = args::player(c.str("player")) {
            host.set_camera_entity(player);
        }
        let _ = host.chat_line(Text::literal("Sneak to un-spectate."));
        SPECTATING.set(true);
        Ok(())
    }))
});

/// `StaticListener`: any key or button while sneak's key is held. True: it is cancelled.
pub fn spectate_input(host: Host) -> bool {
    if !SPECTATING.get() || !matches!(host.mapping_physical_down("key.sneak"), Ok(Some(true))) {
        return false;
    }
    view_self(host);
    SPECTATING.set(false);
    true
}

const WASP: Command = Command::new("wasp", "Sets the auto wasp target.", &[], |b| {
    b.then(lit("reset").executes(|_, host| {
        if let Some(wasp) = modules::get("auto-wasp").filter(|m| m.is_active()) {
            modules::toggle(&wasp, host);
        }
        Ok(())
    }))
    .then(arg("player", Ty::Custom(&args::PLAYER)).executes(|c, host| {
        let Some(player) = args::player(c.str("player")) else { return Ok(()) };
        if Some(player) == crate::utils::me(host) {
            return Err("You cannot target yourself!".to_owned());
        }
        crate::modules::movement::auto_wasp::set_target(player);
        if let Some(wasp) = modules::get("auto-wasp") {
            modules::enable(&wasp, host);
        }
        let name = crate::utils::entity_name(host, player);
        WASP.info(host, &format!("{name} set as target."));
        Ok(())
    }))
});

fn add_fake(name: Option<&str>) {
    let (set, health, copy_inv) = modules::player::fake_player::values();
    let name = name.map_or(set, str::to_owned);
    player_ops::soon(move || fakeplayer::add(&name, health, copy_inv));
}
const FAKE_PLAYER: Command = Command::new("fake-player", "Manages fake players that you can use for testing.", &[], |b| {
    b.then(
        lit("add")
            .executes(|_, _| {
                add_fake(None);
                Ok(())
            })
            .then(arg("name", Ty::Word).executes(|c, _| {
                add_fake(Some(c.str("name")));
                Ok(())
            })),
    )
    .then(lit("remove").then(arg("fp", Ty::Custom(&args::FAKE_PLAYER)).executes(|c, host| {
        let name = c.str("fp").to_owned();
        if fakeplayer::get(&name).is_none() {
            FAKE_PLAYER.error(host, "Couldn't find a Fake Player with that name.");
            return Ok(());
        }
        FAKE_PLAYER.info(host, &format!("Removed Fake Player {name}."));
        player_ops::soon(move || fakeplayer::remove(&name));
        Ok(())
    })))
    .then(lit("clear").executes(|_, _| {
        player_ops::soon(fakeplayer::clear);
        Ok(())
    }))
    .then(lit("list").executes(|_, host| {
        FAKE_PLAYER.info(host, &format!("--- Fake Players ((highlight){}(default)) ---", fakeplayer::count()));
        for (_, name) in fakeplayer::all() {
            crate::chat::info(host, &format!("(highlight){name}"));
        }
        Ok(())
    }))
});

const GAMEMODE: Command = Command::new("gamemode", "Changes your gamemode client-side.", &["gm"], |mut b| {
    for (id, name) in ["survival", "creative", "adventure", "spectator"].into_iter().enumerate() {
        b = b.then(lit(name).executes(move |_, _| {
            game::set_mode(id as i32);
            Ok(())
        }));
    }
    b
});

fn rotate(host: Host, f: impl FnOnce([f32; 2]) -> [f32; 2]) -> Run {
    if let Some(at) = host.local_rotation() {
        let [yaw, pitch] = f(at);
        let _ = host.set_local_rotation(yaw, pitch);
    }
    Ok(())
}
fn add_pitch(pitch: f32, by: f32) -> f32 {
    let pitch = pitch + by;
    if pitch >= 0.0 { pitch.min(90.0) } else { pitch.max(-90.0) }
}
/// `Mth.wrapDegrees`
fn wrap_degrees(d: f32) -> f32 {
    let d = d % 360.0;
    if d >= 180.0 {
        d - 360.0
    } else if d < -180.0 {
        d + 360.0
    } else {
        d
    }
}

const ROTATION: Command = Command::new("rotation", "Modifies your rotation.", &[], |b| {
    b.then(
        lit("set")
            .then(arg("direction", Ty::Direction).executes(|c, host| {
                let (yaw, pitch) = match c.str("direction") {
                    "down" => (270.0, 90.0),
                    "up" => (270.0, -90.0),
                    "north" => (180.0, 0.0),
                    "west" => (90.0, 0.0),
                    "east" => (270.0, 0.0),
                    _ => (0.0, 0.0),
                };
                rotate(host, |_| [yaw, pitch])
            }))
            .then(
                arg("pitch", Ty::Float(-90.0, 90.0))
                    .executes(|c, host| rotate(host, |[yaw, _]| [yaw, c.float("pitch")]))
                    .then(
                        arg("yaw", Ty::Float(-180.0, 180.0))
                            .executes(|c, host| rotate(host, |_| [c.float("yaw"), c.float("pitch")])),
                    ),
            ),
    )
    .then(
        lit("add").then(
            arg("pitch", Ty::Float(-90.0, 90.0))
                .executes(|c, host| rotate(host, |[yaw, pitch]| [yaw, add_pitch(pitch, c.float("pitch"))]))
                .then(arg("yaw", Ty::Float(-180.0, 180.0)).executes(|c, host| {
                    rotate(host, |[yaw, pitch]| [wrap_degrees(yaw + c.float("yaw")), add_pitch(pitch, c.float("pitch"))])
                })),
        ),
    )
});

const FOV: Command = Command::new("fov", "Changes your fov.", &[], |b| {
    b.then(arg("fov", Ty::Int(1, 180)).executes(|c, _| {
        game::set_fov(c.int("fov") as f32);
        Ok(())
    }))
});

/// `KeypressHandler`
#[derive(Clone, Copy)]
struct Keypress {
    key: &'static str,
    total: i32,
    ticks: i32,
}
thread_local! {
    static KEYPRESSES: RefCell<Vec<Keypress>> = RefCell::default();
}

const HOLD_KEYS: [(&str, &str); 9] = [
    ("key.forward", "forwards"),
    ("key.back", "backwards"),
    ("key.left", "left"),
    ("key.right", "right"),
    ("key.jump", "jump"),
    ("key.sneak", "sneak"),
    ("key.sprint", "sprint"),
    ("key.use", "use"),
    ("key.attack", "attack"),
];
const PRESS_KEYS: [(&str, &str); 11] = [
    ("key.swapOffhand", "swap"),
    ("key.drop", "drop"),
    ("key.hotbar.1", "hotbar.1"),
    ("key.hotbar.2", "hotbar.2"),
    ("key.hotbar.3", "hotbar.3"),
    ("key.hotbar.4", "hotbar.4"),
    ("key.hotbar.5", "hotbar.5"),
    ("key.hotbar.6", "hotbar.6"),
    ("key.hotbar.7", "hotbar.7"),
    ("key.hotbar.8", "hotbar.8"),
    ("key.hotbar.9", "hotbar.9"),
];

fn hold(key: &'static str, ticks: i32) -> Run {
    KEYPRESSES.with_borrow_mut(|k| k.push(Keypress { key, total: ticks, ticks }));
    Ok(())
}
fn press(host: Host, key: &str) {
    let _ = host.click_mapping(key);
}

const INPUT: Command = Command::new("input", "Keyboard input simulation.", &[], |mut b| {
    for (key, name) in HOLD_KEYS {
        b = b.then(
            lit(name)
                .executes(move |_, _| hold(key, 1))
                .then(arg("ticks", Ty::Int(1, i32::MAX)).executes(move |c, _| hold(key, c.int("ticks")))),
        );
    }
    for (key, name) in PRESS_KEYS {
        b = b.then(lit(name).executes(move |_, host| {
            press(host, key);
            Ok(())
        }));
    }
    b.then(lit("clear").executes(|_, host| {
        if KEYPRESSES.take().is_empty() {
            INPUT.warning(host, "No active keypress handlers.");
        } else {
            INPUT.info(host, "Cleared all keypress handlers.");
        }
        Ok(())
    }))
    .then(lit("list").executes(|_, host| {
        let active = KEYPRESSES.with_borrow(Clone::clone);
        if active.is_empty() {
            INPUT.warning(host, "No active keypress handlers.");
        } else {
            INPUT.info(host, "Active keypress handlers: ");
            for (i, k) in active.iter().enumerate() {
                let name = host.translate(k.key).unwrap_or_else(|| k.key.to_owned());
                let line = format!(
                    "(highlight){i}(default) - (highlight){name} {}(default) ticks left out of (highlight){}(default).",
                    k.ticks, k.total
                );
                INPUT.info(host, &line);
            }
        }
        Ok(())
    }))
    .then(lit("remove").then(arg("index", Ty::Int(0, i32::MAX)).executes(|c, host| {
        let index = c.int("index") as usize;
        if index >= KEYPRESSES.with_borrow(Vec::len) {
            INPUT.warning(host, "Index out of range.");
        } else {
            INPUT.info(host, "Removed keypress handler.");
            KEYPRESSES.with_borrow_mut(|k| k.remove(index));
        }
        Ok(())
    })))
});

pub fn tick_post(host: Host) {
    let mut active = KEYPRESSES.take();
    active.retain_mut(|k| {
        if k.ticks == k.total {
            press(host, k.key);
        }
        let held = k.ticks > 0;
        k.ticks -= 1;
        let _ = host.set_mapping_down(k.key, held);
        held
    });
    KEYPRESSES.set(active);
}

const SAY: Command = Command::new("say", "Sends messages in chat.", &[], |b| {
    b.then(arg("message", Ty::Greedy).executes(|c, host| {
        let script = starscript::meteor::compile(c.str("message"), "SayCommand");
        if let Some(message) = script.and_then(|s| starscript::meteor::run(host, &s, "SayCommand")) {
            game::say(&message);
        }
        Ok(())
    }))
});
