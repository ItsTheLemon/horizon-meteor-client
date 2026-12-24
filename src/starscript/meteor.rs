//! `utils.misc.MeteorStarscript`: the names Meteor's scripts can use.
use super::{Error, Fault, Script, Section, Value, ValueMap, Vm};
use crate::modules;
use crate::settings::capitalize;
use crate::systems::trackers;
use crate::utils::{self, Dimension, fixed, names};
use mod_api::*;
use std::cell::Cell;
use std::rc::Rc;

/// `MeteorClient.VERSION`, without and with the build number.
pub const VERSION: &str = "26.3 55";

thread_local! {
    static GLOBALS: ValueMap = globals();
    static LAST_STATS_REQUEST: Cell<i64> = const { Cell::new(0) };
}

/// `MeteorStarscript.ss`.
pub fn ss() -> ValueMap {
    GLOBALS.with(Clone::clone)
}

fn position(host: &dyn ClientHost, camera: bool) -> [f64; 3] {
    if camera {
        return host.camera().map_or([0.0; 3], |c| c.position);
    }
    local(host).and_then(|e| e.position(host)).unwrap_or_default()
}

fn local(host: &dyn ClientHost) -> Option<EntityRef> {
    host.local_player().map(|p| p.entity())
}

/// Yaw and pitch.
fn rotation(host: &dyn ClientHost, camera: bool) -> [f32; 2] {
    if camera {
        return host.camera().map_or([0.0; 2], |c| [c.yaw, c.pitch]);
    }
    host.local_rotation().unwrap_or_default()
}

fn angle(degrees: f32) -> Value {
    let mut a = degrees % 360.0;
    if a < 0.0 {
        a += 360.0;
    }
    if a > 180.0 {
        a -= 360.0;
    }
    a.into()
}

fn pos_text(p: [f64; 3]) -> Value {
    format!("X: {} Y: {} Z: {}", fixed(p[0], 0), fixed(p[1], 0), fixed(p[2], 0)).into()
}

fn pos_map(p: [f64; 3]) -> Value {
    let m = ValueMap::default();
    m.set("_toString", pos_text(p)).set("x", p[0]).set("y", p[1]).set("z", p[2]);
    m.into()
}

/// `pos` and `opposite_dim_pos` of the camera or the player.
fn positions(map: &ValueMap, camera: bool) {
    for (name, opposite) in [("pos", false), ("opposite_dim_pos", true)] {
        let at = move |host: &dyn ClientHost| {
            let mut p = position(host, camera);
            if opposite {
                let by = Dimension::now(host).scale();
                (p[0], p[2]) = (p[0] * by, p[2] * by);
            }
            p
        };
        let pos = ValueMap::default();
        pos.supply("_toString", move |h| pos_text(at(h)));
        for (i, axis) in ["x", "y", "z"].into_iter().enumerate() {
            pos.supply(axis, move |h| at(h)[i].into());
        }
        map.set(name, pos);
    }
    map.supply("yaw", move |h| angle(rotation(h, camera)[0]));
    map.supply("pitch", move |h| angle(rotation(h, camera)[1]));
    map.supply("direction", move |h| {
        let (name, axis) = utils::horizontal_direction(rotation(h, camera)[0]);
        let m = ValueMap::default();
        m.set("_toString", format!("{name} {axis}")).set("name", name).set("axis", axis);
        m.into()
    });
}

/// `wrap(ItemStack)`; `None` is the empty stack.
fn wrap_stack(host: &dyn ClientHost, stack: Option<&ItemStack>) -> Value {
    let id = stack.map_or("minecraft:air".to_owned(), |s| s.item().id(host));
    let name = if stack.is_some() { names::item(host, &id) } else { String::new() };
    let count = stack.map_or(0, ItemStack::count) as i32;
    let max = stack.map_or(0, |s| crate::inv::max_damage(host, s)) as i32;
    let left = if max > 0 { max - stack.map_or(0, ItemStack::damage) as i32 } else { 0 };
    let m = ValueMap::default();
    m.set("_toString", if count <= 1 { name.clone() } else { format!("{name} {count}x") })
        .set("name", name)
        .set("id", id)
        .set("count", count)
        .set("durability", left)
        .set("max_durability", max);
    m.into()
}

fn wrap_entity(host: &dyn ClientHost, e: EntityRef) -> Value {
    let m = ValueMap::default();
    m.set("_toString", e.name(host).unwrap_or_default())
        .set("id", utils::kind(host, e))
        .set("health", crate::mobs::health(host, e).unwrap_or(0.0))
        .set("absorption", crate::mobs::absorption(host, e))
        .set("pos", pos_map(e.position(host).unwrap_or_default()));
    m.into()
}

fn wrap_block(host: &dyn ClientHost, pos: [i32; 3], state: BlockState) -> Value {
    let id = state.block().id(host);
    let m = ValueMap::default();
    m.set("_toString", names::block(host, &id)).set("id", id).set("pos", pos_map(pos.map(f64::from)));
    m.into()
}

fn count(vm: usize, wanted: usize, name: &str) -> Result<(), Fault> {
    let s = if wanted == 1 { "" } else { "s" };
    if vm == wanted { Ok(()) } else { Err(format!("{name}() requires {wanted} argument{s}, got {vm}.")) }
}

/// `popIdentifier`.
fn identifier(vm: &mut Vm, message: &str) -> Result<String, Fault> {
    let text = vm.pop_string(message)?;
    let (space, path) = text.split_once(':').map_or(("minecraft", &*text), |(a, b)| (if a.is_empty() { "minecraft" } else { a }, b));
    let good = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-.".contains(c);
    if !space.chars().all(good) {
        return Err(format!("Non [a-z0-9_.-] character in namespace of location: {space}:{path}"));
    }
    if path.chars().any(|c| !good(c) && c != '/') {
        return Err(format!("Non [a-z0-9/._-] character in path of location: {space}:{path}"));
    }
    Ok(format!("{space}:{path}"))
}

fn effect(vm: &mut Vm, args: usize, name: &str) -> Result<Option<ActiveEffect>, Fault> {
    if args < 1 {
        return Err(format!("player.{name}() requires 1 argument, got {args}."));
    }
    let Some(player) = vm.host.local_player() else { return Ok(None) };
    let id = identifier(vm, &format!("First argument to player.{name}() needs to a string."))?;
    Ok(vm.host.effect_key(&id).and_then(|k| vm.host.living(player.entity())?.effect(vm.host, k)))
}

fn get_stat(vm: &mut Vm, args: usize) -> Result<Value, Fault> {
    if args < 1 {
        return Err(format!("player.get_stat() requires 1 argument, got {args}."));
    }
    if vm.host.local_player().is_none() {
        return Ok(0.into());
    }
    let now = utils::millis();
    if (now - LAST_STATS_REQUEST.get()) / 1000 >= 1 {
        crate::gui::later(|host| {
            // ServerboundClientCommandPacket.Action.REQUEST_STATS
            if let Ok(id) = Identifier::parse("minecraft:client_command") {
                let _ = host.send_packet(ServerboundPlayPacket::new(id, vec![1]));
            }
        });
        LAST_STATS_REQUEST.set(now);
    }
    let kind = if args > 1 {
        vm.pop_string("First argument to player.get_stat() needs to be a string.")?
    } else {
        "custom".into()
    };
    let which = if args > 1 { "Second" } else { "First" };
    let id = identifier(vm, &format!("{which} argument to player.get_stat() needs to be a string."))?;
    let registry = match &*kind {
        "mined" => "minecraft:block",
        "crafted" | "used" | "broken" | "picked_up" | "dropped" => "minecraft:item",
        "killed" | "killed_by" => "minecraft:entity_type",
        "custom" => "minecraft:custom_stat",
        _ => return Ok(0.into()),
    };
    Ok(trackers::stat(vm.host, &kind, registry, &id).into())
}

fn module_info(vm: &mut Vm, args: usize) -> Result<Value, Fault> {
    count(args, 1, "meteor.get_module_info")?;
    let name = vm.pop_string("First argument to meteor.get_module_info() needs to be a string.")?;
    let info = modules::get(&name).filter(|m| m.is_active()).and_then(|m| m.behaviour.try_borrow().ok()?.info_string());
    Ok(info.unwrap_or_default().into())
}

fn module_setting(vm: &mut Vm, args: usize) -> Result<Value, Fault> {
    count(args, 2, "meteor.get_module_setting")?;
    let setting = vm.pop_string("Second argument to meteor.get_module_setting() needs to be a string.")?;
    let name = vm.pop_string("First argument to meteor.get_module_setting() needs to be a string.")?;
    let Some(module) = modules::get(&name) else {
        return Err(format!("Unable to get module {name} for meteor.get_module_setting()"));
    };
    let Some(s) = module.settings.get(&setting) else {
        return Err(format!("Unable to get setting {setting} for module {name} for meteor.get_module_setting()"));
    };
    Ok(s.starscript())
}

fn crosshair(host: &dyn ClientHost) -> Value {
    if host.client_session().client_level().is_none() {
        return Value::Null;
    }
    match host.crosshair_target() {
        None => "".into(),
        Some(CrosshairTarget::Block { pos, state, .. }) => wrap_block(host, [pos.x, pos.y, pos.z], state),
        Some(CrosshairTarget::Entity { entity, .. }) => wrap_entity(host, entity),
        #[allow(unreachable_patterns)]
        _ => "".into(),
    }
}

fn biome(host: &dyn ClientHost) -> Value {
    let (Some(e), Some(level)) = (local(host), host.client_session().client_level()) else { return "".into() };
    let at = e.position(host).unwrap_or_default().map(|v| v.floor() as i32);
    let Some(id) = level.client_biome(host, at) else { return "Unknown".into() };
    let path = id.split_once(':').map_or(&*id, |(_, p)| p);
    path.split('_').map(capitalize).collect::<Vec<_>>().join(" ").into()
}

fn game_mode(host: &dyn ClientHost) -> Value {
    match host.local_player().and_then(|p| p.game_mode(host)) {
        None => Value::Null,
        Some(GameMode::Survival) => "Survival".into(),
        Some(GameMode::Creative) => "Creative".into(),
        Some(GameMode::Adventure) => "Adventure".into(),
        Some(GameMode::Spectator) => "Spectator".into(),
    }
}

/// A number that is 0 without a player.
fn player_number(map: &ValueMap, name: &str, get: impl Fn(&dyn ClientHost, PlayerRef) -> Option<f64> + 'static) {
    map.supply(name, move |h| h.local_player().and_then(|p| get(h, p)).unwrap_or(0.0).into());
}

fn globals() -> ValueMap {
    let ss = ValueMap::default();
    super::standard_library(&ss);
    crate::pathing::starscript(&ss);

    ss.supply("mc_version", |h| h.game_version().into());
    ss.supply("fps", |h| h.client_session().client_frame_stats().map_or(0, |f| f.fps as i32).into());
    ss.supply("ping", |h| h.client_session().client_latency().map_or(0, |p| p as i32).into());
    ss.supply("time", |_| {
        // DateTimeFormatter.ofLocalizedTime(SHORT) in English
        let t = utils::local_time();
        let (hour, half) = ((t.hour + 11) % 12 + 1, if t.hour < 12 { "AM" } else { "PM" });
        format!("{hour}:{:02}\u{202f}{half}", t.minute).into()
    });
    ss.supply("cps", |_| trackers::cps().into());

    let meteor = ValueMap::default();
    meteor.set("name", "Meteor Client").set("version", VERSION);
    meteor.supply("modules", |_| (modules::all().len() as i32).into());
    meteor.supply("active_modules", |_| (modules::active().len() as i32).into());
    meteor.function("is_module_active", |vm, n| {
        count(n, 1, "meteor.is_module_active")?;
        let name = vm.pop_string("First argument to meteor.is_module_active() needs to be a string.")?;
        Ok(modules::get(&name).is_some_and(|m| m.is_active()).into())
    });
    meteor.function("get_module_info", module_info);
    meteor.function("get_module_setting", module_setting);
    meteor.supply("prefix", |_| crate::systems::config::get().prefix.get().into());
    ss.set("meteor", meteor);

    let camera = ValueMap::default();
    positions(&camera, true);
    ss.set("camera", camera);

    let player = ValueMap::default();
    positions(&player, false);
    player.supply("_toString", |_| crate::gui::multiplayer::user().into());
    player_number(&player, "health", |h, p| crate::mobs::health(h, p.entity()).map(f64::from));
    player_number(&player, "absorption", |h, p| Some(crate::mobs::absorption(h, p.entity()) as f64));
    player_number(&player, "hunger", |h, p| p.food(h).map(|f| f.level as f64));
    player_number(&player, "saturation", |h, p| p.food(h).map(|f| f.saturation as f64));
    player.supply("speed", |h| {
        let v = utils::player_speed(h);
        (v[0] * v[0] + v[2] * v[2]).sqrt().into()
    });
    let speed = ValueMap::default();
    speed.supply("_toString", |h| {
        if h.local_player().is_none() {
            return "".into();
        }
        let v = utils::player_speed(h).map(super::double_to_string);
        format!("({}, {}, {})", v[0], v[1], v[2]).into()
    });
    for (i, axis) in ["x", "y", "z"].into_iter().enumerate() {
        speed.supply(axis, move |h| utils::player_speed(h)[i].into());
    }
    player.set("speed_all", speed);
    player_number(&player, "breaking_progress", |h, p| match p.block_breaking(h)? {
        BlockBreakingState::Breaking { progress, .. } => Some(progress as f64),
        _ => None,
    });
    player.supply("biome", biome);
    player.supply("dimension", |h| Dimension::now(h).name().into());
    player.supply("opposite_dimension", |h| Dimension::now(h).opposite().name().into());
    player.supply("gamemode", game_mode);
    let hand = |h: &dyn ClientHost, get: fn(&dyn ClientHost) -> Option<ItemStack>| {
        if h.local_player().is_none() { Value::Null } else { wrap_stack(h, get(h).as_ref()) }
    };
    player.supply("hand", move |h| hand(h, crate::inv::main_hand));
    player.supply("offhand", move |h| hand(h, crate::inv::off_hand));
    player.supply("hand_or_offhand", move |h| hand(h, |h| crate::inv::main_hand(h).or_else(|| crate::inv::off_hand(h))));
    player.function("get_item", |vm, n| {
        count(n, 1, "player.get_item")?;
        let i = vm.pop_number("First argument to player.get_item() needs to be a number.")? as i32;
        if i < 0 {
            return Err("First argument to player.get_item() needs to be a non-negative integer.".to_owned());
        }
        if vm.host.local_player().is_none() {
            return Ok(Value::Null);
        }
        Ok(wrap_stack(vm.host, crate::inv::stack(vm.host, i).as_ref()))
    });
    player.function("count_items", |vm, n| {
        count(n, 1, "player.count_items")?;
        let id = vm.pop_string("First argument to player.count_items() needs to be a string.")?;
        let id = crate::settings::namespaced(&id);
        if vm.host.local_player().is_none() || id == "minecraft:air" || crate::inv::key(vm.host, &id).is_none() {
            return Ok(0.into());
        }
        let found = crate::inv::find(vm.host, &|s| crate::inv::is(vm.host, s, &id));
        Ok((found.count as i32).into())
    });
    let xp = ValueMap::default();
    player_number(&xp, "level", |h, p| p.experience(h).map(|x| x.level as f64));
    player_number(&xp, "progress", |h, p| p.experience(h).map(|x| x.progress as f64));
    player_number(&xp, "total", |h, p| p.experience(h).map(|x| x.total as f64));
    player.set("xp", xp);
    player.function("has_potion_effect", |vm, n| Ok(effect(vm, n, "has_potion_effect")?.is_some().into()));
    player.function("get_potion_effect", |vm, n| {
        Ok(effect(vm, n, "get_potion_effect")?.map_or(Value::Null, |e| {
            let m = ValueMap::default();
            m.set("duration", e.duration).set("level", e.amplifier + 1);
            m.into()
        }))
    });
    player.function("get_stat", get_stat);
    ss.set("player", player);

    let target = ValueMap::default();
    target.supply("type", |h| match h.crosshair_target() {
        Some(CrosshairTarget::Block { .. }) => "block".into(),
        Some(CrosshairTarget::Entity { .. }) => "entity".into(),
        _ => "miss".into(),
    });
    target.supply("value", crosshair);
    ss.set("crosshair_target", target);

    let server = ValueMap::default();
    server.supply("_toString", |h| utils::world_name(h).into());
    server.supply("tps", |h| trackers::tick_rate(h).into());
    server.supply("time", |h| utils::world_time(h).into());
    server.supply("weather", |h| {
        let Some(level) = h.client_session().client_level() else { return "".into() };
        if level.is_thundering(h) == Some(true) {
            "Thunder"
        } else if level.is_raining(h) == Some(true) {
            "Rain"
        } else {
            "Clear"
        }
        .into()
    });
    server.supply("player_count", |h| h.client_session().client_tab_list().map_or(0, |t| t.entries.len() as i32).into());
    server.supply("difficulty", |h| {
        let level = h.client_session().client_level();
        level.map(|_| crate::client::difficulty().to_uppercase()).unwrap_or_default().into()
    });
    ss.set("server", server);
    ss
}

/// `MeteorStarscript.compile`. `caller` is the Java class named in a printed error.
pub fn compile(source: &str, caller: &'static str) -> Option<Rc<Script>> {
    let parsed = super::parse(source);
    for e in &parsed.errors {
        print_error(None, e, caller);
    }
    parsed.errors.is_empty().then(|| Rc::new(super::compile(&parsed)))
}

/// `MeteorStarscript.runSection`.
pub fn run_sections(host: &dyn ClientHost, script: &Script, caller: &'static str) -> Option<Vec<Section>> {
    GLOBALS.with(|g| super::run(script, g, host)).map_err(|e| print(format!("{e} (from {caller})"))).ok()
}

/// `ss.run`: a failure is its message.
pub fn try_sections(host: &dyn ClientHost, script: &Script) -> Result<Vec<Section>, String> {
    GLOBALS.with(|g| super::run(script, g, host)).map_err(|e| e.to_string())
}

/// `MeteorStarscript.run`.
pub fn run(host: &dyn ClientHost, script: &Script, caller: &'static str) -> Option<String> {
    Some(run_sections(host, script, caller)?.into_iter().map(|s| s.text).collect())
}

/// `printChatError(i, error)`.
pub fn print_error(line: Option<usize>, e: &Error, caller: &'static str) {
    let line = line.map(|i| format!("{i}, ")).unwrap_or_default();
    print(format!("{line}{} '{}': {} (from {caller})", e.character, e.ch, e.message));
}

fn print(message: String) {
    crate::gui::later(move |host| crate::chat::error_prefix(host, "Starscript", &message));
}
