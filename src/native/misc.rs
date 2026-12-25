// What commands and misc modules need of the game: a support module compiled inside the game's
// `game::remote` module (horizon-mod.toml, [[native.module]] "meteor_misc"). `OPS` hands it to
// mod_meteor_client::client.
use super::*;
use horizon_client::command::args::suggest_resources;
use horizon_client::command::{
    Arg, ArgType, CommandError, CustomArgument, CustomArgumentKind, CustomSuggestion, Dispatcher, Reader, SuggestionsBuilder,
};
use std::sync::Arc;
use mod_meteor_client::commands as ours;
use mod_meteor_client::client::Ops;

pub fn arm(game: &mut Game<'_>) {
    mod_meteor_client::client::note_difficulty(game.ui.difficulty);
    mod_meteor_client::client::arm(game as *mut Game<'_> as *mut (), &OPS);
    super::meteor_sync::sync(game);
}

pub static OPS: Ops = Ops {
    build: misc_build,
    parse: misc_parse,
    usage: misc_usage,
    add_recent: |g, text| misc_game(g).ui.chat.add_recent(text),
    packet_names: misc_packet_names,
    send_brand: super::meteor_sync::send_brand,
    registry_ids: misc_registry_ids,
    entity_categories: misc_entity_categories,
    move_packet: misc_move_packet,
    set_position: misc_set_position,
    vehicle: |g| misc_vehicle(misc_game(g)).map(|m| m.position),
    set_vehicle_position: misc_set_vehicle_position,
    vehicle_packet: misc_vehicle_packet,
    input_packet: |g, flags| {
        misc_game(g).send(S::PlayerInput(play::PlayerInput { flags }));
    },
    set_mode: misc_set_mode,
    drop_held: |g, all| misc_game(g).remote_drop(all),
    abilities: |g| {
        let game = misc_game(g);
        (game.player.as_ref().is_some_and(|p| p.invulnerable), game.creative)
    },
    set_fov: |g, fov| misc_game(g).settings.fov = fov,
    push_pack: misc_push_pack,
    say: |g, message| misc_game(g).send_signed_chat(message),
    ask_suggestions: |g, id, command| {
        let mut w = horizon_protocol::buf::Writer::new();
        w.varint(id);
        w.string(command);
        misc_game(g).send(S::Unknown(horizon_protocol::ids::play::serverbound::COMMAND_SUGGESTION, w.data));
    },
    server_state: misc_server_state,
    give: misc_give,
    patch_held: |g, patch| {
        let game = misc_game(g);
        let count = game.inventory[game.selected].as_ref().map_or(1, |s| s.count);
        game.inventory[game.selected] = misc_held_with(game, &patch, count as i32);
    },
    patch_offhand: |g, patch| {
        let game = misc_game(g);
        let Some(held) = game.offhand.clone() else { return };
        let (damage, extra) = horizon_client::item_data::decode_components_for_item(&held.item, Some(&Tag::Compound(patch)));
        game.offhand = Some(ItemStack { damage, extra, ..held });
    },
    book_pages: |g, slot| {
        let game = misc_game(g);
        let stack = if slot == 40 { game.offhand.as_ref() } else { game.inventory.get(slot as usize).and_then(Option::as_ref) };
        stack.map(crate::game::books::meteor_books::pages_of).unwrap_or_default()
    },
    edit_book: |g, slot, pages, title| misc_game(g).send(S::EditBook(play::EditBook { slot, pages, title })),
    split_text: |g, text, width| {
        let font = &misc_game(g).gui.atlas.font;
        font.split_formatted(&Text::literal(text), width as f32).iter().map(Text::plain).collect()
    },
    instrument: |g, [x, y, z]| {
        let game = misc_game(g);
        let state = game.world.block(x, y, z);
        game.res.behaviours().facts(state).instrument
    },
    set_held: |g, patch, count| {
        let game = misc_game(g);
        let stack = misc_held_with(game, &patch, count);
        let slot = game.selected;
        misc_set_slot(game, slot, stack);
    },
    validate_held: misc_validate,
    held_nbt: |g| {
        let game = misc_game(g);
        let tag = Tag::Compound(misc_item_tag(game, game.inventory[game.selected].as_ref()?));
        let pretty = horizon_client::api_text::to_api(&horizon_client::snbt::pretty(&tag)).ok()?;
        Some((pretty, horizon_client::snbt::to_snbt(&tag)))
    },
    frame_item: |g, id| {
        let game = misc_game(g);
        let frame = game.item_frames.iter().find(|f| f.id == id)?;
        Some(misc_item_tag(game, frame.item.as_ref()?))
    },
    view_inventory: |g, items| {
        let game = misc_game(g);
        let stacks = items.into_iter().map(|t| t.and_then(|t| misc_stack(&t))).collect();
        MISC_VIEW.set(Some((stacks, false)));
        if game.screen != Screen::Inventory {
            game.open_player_inventory();
        }
    },
    viewing_inventory: |g| {
        let viewing = misc_game(g).screen == Screen::Inventory && MISC_VIEW.with_borrow(Option::is_some);
        if !viewing {
            MISC_VIEW.set(None);
        }
        viewing
    },
    plain: |g, tag| {
        let lang = misc_game(g).remote.as_ref().map(|r| r.lang.clone()).unwrap_or_default();
        plain(tag, &lang)
    },
    to_snbt: horizon_client::snbt::to_snbt,
    parse_snbt: |text| {
        let (tag, end) = horizon_core::nbt::parse_snbt(text).ok()?;
        text.get(end..)?.trim().is_empty().then_some(tag)
    },
    nbt_path: |path, tag| {
        let path = horizon_client_core::nbt_path::NbtPath::parse(path).map_err(|e| (e.key, e.args, e.cursor))?;
        Ok(path.get(tag).unwrap_or_default())
    },
    component_ids: || &horizon_assets::item_model::DATA_COMPONENT_TYPES,
};

fn misc_server_state(game: *mut ()) -> mod_meteor_client::client::ServerState {
    let game = misc_game(game);
    // a row of the server list was pinged; a direct connection's ServerData was not
    let ping = game.server_packs.server_name.as_ref().and(game.remote.as_ref()).and_then(|r| mod_meteor_client::client::pinged(&r.session.address));
    let at = game.player.as_ref().map_or([0.0; 3], |p| p.position.components());
    let local = game.local_difficulty(at);
    let clock = game.dimension_type().default_clock.clone().map_or(0, |c| game.named_clock_time(&c));
    mod_meteor_client::client::ServerState {
        motd: ping.as_ref().map(|p| p.motd.clone()),
        version: ping.as_ref().map_or_else(|| "26.3".to_owned(), |p| p.version.clone()),
        protocol: match (&ping, game.remote.as_ref()) {
            (Some(_), Some(r)) => i64::from(r.session.server_version().protocol()),
            _ => i64::from(horizon_protocol::PROTOCOL_VERSION),
        },
        difficulty: game.ui.difficulty,
        local_difficulty: local.effective,
        clock,
    }
}

/// `game` is the armed pointer: the game itself, called on its own thread from inside its hook.
fn misc_game<'a>(game: *mut ()) -> &'a mut Game<'a> {
    unsafe { &mut *(game as *mut Game<'a>) }
}

fn misc_custom(c: &'static ours::Custom) -> ArgType {
    let kind = match c.reads {
        ours::Reads::String => CustomArgumentKind::Quotable,
        ours::Reads::Rest => CustomArgumentKind::Greedy,
        ours::Reads::Id => CustomArgumentKind::Id,
    };
    ArgType::Custom(CustomArgument::new(
        c.id,
        kind,
        move |text| (c.parse)(text).map_err(horizon_client::text::Text::literal),
        move |_, typed| {
            let mut b = SuggestionsBuilder::new(typed, 0);
            match ours::candidates(c) {
                ours::Candidates::Names(names) => b.suggest_matching(names.iter().map(String::as_str)),
                ours::Candidates::Ids(ids) => suggest_resources(&mut b, &ids, ""),
            }
            b.out.into_iter().map(|s| CustomSuggestion { text: s.text, tooltip: None, replace_start: None }).collect()
        },
    ))
}

type MiscRegistries = Arc<horizon_client::command::args::Registries>;

thread_local! {
    /// The line being parsed, to tell where in it a component map went wrong.
    static MISC_LINE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// `ComponentMapReader`: the `[..]` part of an item argument, so it is read behind an item's name.
const MISC_ITEM: &str = "stone";

fn misc_components(registries: MiscRegistries) -> ArgType {
    let parse = registries.clone();
    ArgType::Custom(CustomArgument::new(
        "meteor:component_map",
        CustomArgumentKind::Greedy,
        move |text| {
            let whole = format!("{MISC_ITEM}{text}");
            let mut reader = Reader::new(&whole);
            let read = horizon_client::command::item::parse_stack(&mut reader, &parse);
            // the reader knows no removals
            let removal = text.trim_start_matches('[').trim_start().starts_with('!');
            let error = match read {
                Ok(item) if reader.cursor == whole.len() && item.components.is_some() && !removal => return Ok(text.to_owned()),
                Ok(_) => CommandError { cursor: reader.cursor.min(MISC_ITEM.len()), ..misc_expected() },
                Err(e) => e,
            };
            // positions as in the whole line
            let line = MISC_LINE.with_borrow(Clone::clone);
            let line = if line.ends_with(text) { line } else { text.to_owned() };
            let cursor = line.len() - text.len() + error.cursor.saturating_sub(MISC_ITEM.len());
            Err(CommandError { input: Some(line), cursor, ..error }.with_context())
        },
        move |_, typed| {
            let whole = format!("{MISC_ITEM}{typed}");
            let mut b = SuggestionsBuilder::new(&whole, 0);
            horizon_client::command::item::suggest_stack(&mut b, &registries);
            b.out
                .into_iter()
                .filter(|s| s.range.0 >= MISC_ITEM.len() && s.text != "!")
                .map(|s| CustomSuggestion { text: s.text, tooltip: None, replace_start: Some(s.range.0 - MISC_ITEM.len()) })
                .collect()
        },
    ))
}
fn misc_expected() -> CommandError {
    CommandError::tr("parsing.expected", &[&'['])
}

fn misc_add(d: &mut Dispatcher, parent: usize, node: ours::Node, registries: &MiscRegistries) {
    let at = match node.ty {
        None => d.literal(parent, &node.name),
        Some(ty) => {
            let ty = match ty {
                ours::Ty::Int(min, max) => ArgType::Integer { min, max },
                ours::Ty::Double => ArgType::Double { min: -f64::MAX, max: f64::MAX },
                ours::Ty::Float(min, max) => ArgType::Float { min, max },
                ours::Ty::Bool => ArgType::Bool,
                ours::Ty::Word => ArgType::Word,
                ours::Ty::Quoted => ArgType::Str,
                ours::Ty::Block => ArgType::BlockState,
                ours::Ty::Greedy => ArgType::Greedy,
                ours::Ty::Item => ArgType::Item,
                ours::Ty::Components => misc_components(registries.clone()),
                ours::Ty::Time => ArgType::Time { min: 0, max: i32::MAX },
                ours::Ty::BlockPos => ArgType::BlockPos,
                ours::Ty::Direction => {
                    ArgType::StrEnum(&["down", "up", "north", "south", "west", "east"], "argument.enum.invalid")
                }
                ours::Ty::Entry(registry) => ArgType::Res(registry),
                ours::Ty::Custom(c) => misc_custom(c),
            };
            d.argument(parent, &node.name, ty)
        }
    };
    if let Some(run) = node.run {
        d.executes(at, Box::leak(run.to_string().into_boxed_str()));
    }
    for child in node.then {
        misc_add(d, at, child, registries);
    }
}

fn misc_build(game: *mut (), nodes: Vec<ours::Node>) -> std::rc::Rc<dyn std::any::Any> {
    let mut d = Dispatcher::new();
    let registries = Arc::new(misc_game(game).ui.registries.clone());
    for node in nodes {
        misc_add(&mut d, 0, node, &registries);
    }
    std::rc::Rc::new(d)
}

/// `CommandSyntaxException.getMessage()`. Meteor's own exceptions carry no context.
fn misc_message(e: &CommandError) -> String {
    let message = e.message.plain();
    match e.context() {
        Some(context) if !e.key.is_empty() || e.literal_incorrect => {
            format!("{message} at position {}: {context}", e.java_cursor())
        }
        _ => message,
    }
}

fn misc_parse(game: *mut (), tree: &dyn std::any::Any, text: &str) -> ours::Parsed {
    let game = misc_game(game);
    let Some(tree) = tree.downcast_ref::<Dispatcher>() else { return Err(String::new()) };
    MISC_LINE.set(text.to_owned());
    let parsed = tree.parse(text, &game.ui.registries);
    let (context, run) = parsed.executable().map_err(|e| misc_message(&e))?;
    let run = run.parse().map_err(|_| String::new())?;
    let at = game.player.as_ref().map_or([0.0; 3], |p| p.position.components());
    let args = context.args.iter().filter_map(|a| {
        let value = match &a.value {
            Arg::Int(v) => ours::Value::Int(*v),
            Arg::Float(v) => ours::Value::Float(*v),
            Arg::Double(v) => ours::Value::Double(*v),
            Arg::Bool(v) => ours::Value::Bool(*v),
            Arg::Block(b) => ours::Value::Str(if b.id.contains(':') { b.id.clone() } else { format!("minecraft:{}", b.id) }),
            Arg::Custom { kind, value } if **kind == *"meteor:component_map" => {
                match horizon_client::item_data::command_components(value) {
                    Ok(Tag::Compound(c)) => ours::Value::Components(c),
                    _ => return None,
                }
            }
            Arg::Str(v) | Arg::Resource(v) | Arg::Custom { value: v, .. } => ours::Value::Str(v.clone()),
            Arg::Coords(c) => ours::Value::Pos(c.block(at, [game.yaw, game.pitch])),
            Arg::Item(i) => ours::Value::Item(i.id.clone(), i.components.clone()),
            _ => return None,
        };
        Some((a.name.clone(), value))
    });
    Ok((run, args.collect()))
}

fn misc_usage(_: *mut (), tree: &dyn std::any::Any, name: &str) -> Vec<String> {
    let Some(tree) = tree.downcast_ref::<Dispatcher>() else { return Vec::new() };
    tree.find(name).map_or_else(Vec::new, |n| tree.smart_usage(n, 4).into_iter().map(|(_, u)| u).collect())
}

fn misc_packet_names() -> Vec<String> {
    use horizon_protocol::ids::{configuration, handshake, login, play, status};
    let mut out = Vec::new();
    let both: [(&str, &[&[&str]]); 2] = [
        ("clientbound", &[status::clientbound::NAMES, login::clientbound::NAMES, configuration::clientbound::NAMES, play::clientbound::NAMES]),
        (
            "serverbound",
            &[
                handshake::serverbound::NAMES,
                status::serverbound::NAMES,
                login::serverbound::NAMES,
                configuration::serverbound::NAMES,
                play::serverbound::NAMES,
            ],
        ),
    ];
    for (way, lists) in both {
        for name in lists.iter().copied().flatten() {
            let name = format!("{way}/minecraft:{name}");
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

fn misc_registry_ids(game: *mut (), registry: &str) -> Vec<String> {
    let game = misc_game(game);
    if let Some(ids) = game.remote.as_ref().and_then(|r| r.builtin.get(registry)) {
        return ids.names.clone();
    }
    game.ui.registries.ids(registry).to_vec()
}

fn misc_entity_categories(game: *mut ()) -> Vec<(String, mod_api::MobCategory)> {
    let ids = misc_registry_ids(game, "minecraft:entity_type");
    let game = misc_game(game);
    ids.into_iter()
        .map(|id| {
            let category = game.entity_type_classification(&id).unwrap_or(mod_api::MobCategory::Misc);
            (id, category)
        })
        .collect()
}

fn misc_move_packet(game: *mut (), at: Option<[f64; 3]>, on_ground: bool, collision: bool) {
    let game = misc_game(game);
    let flags = u8::from(on_ground) | u8::from(collision) << 1;
    game.send(match at {
        Some([x, y, z]) => S::MovePlayerPos(play::MovePlayerPos { x, y, z, flags }),
        None => S::MovePlayerStatus(play::MovePlayerStatus { flags }),
    });
}

fn misc_set_position(game: *mut (), at: [f64; 3]) {
    misc_game(game).with_local_player_section_observer(|game| {
        if let Some(p) = game.player.as_mut() {
            p.position = Vec3::new(at[0], at[1], at[2]);
        }
    });
}

fn misc_vehicle(game: &Game<'_>) -> Option<play::MoveVehicleRequest> {
    let id = game.riding?;
    let request = |p: Vec3, yaw, pitch, on_ground| play::MoveVehicleRequest { position: p.components(), yaw, pitch, on_ground };
    if let Some(m) = game.mobs.iter().find(|m| m.id == id) {
        return Some(request(m.position, m.yaw, m.head_pitch, m.on_ground));
    }
    if let Some(b) = game.boats.iter().find(|b| b.id == id) {
        return Some(request(b.position, b.yaw, b.pitch, b.on_ground));
    }
    let c = game.carts.iter().find(|c| c.id == id)?;
    Some(request(c.position, c.yaw, c.pitch, c.on_ground))
}

fn misc_set_vehicle_position(game: *mut (), at: [f64; 3]) {
    let game = misc_game(game);
    let Some(id) = game.riding else { return };
    let at = Vec3::new(at[0], at[1], at[2]);
    if let Some(m) = game.mobs.iter_mut().find(|m| m.id == id) {
        m.position = at;
    } else {
        game.boats.for_each_mut(|b| {
            if b.id == id {
                b.position = at;
            }
        });
        game.carts.for_each_mut(|c| {
            if c.id == id {
                c.position = at;
            }
        });
    }
}

fn misc_vehicle_packet(game: *mut ()) {
    let game = misc_game(game);
    if let Some(m) = misc_vehicle(game) {
        game.send(S::MoveVehicle(m));
    }
}

fn misc_set_mode(game: *mut (), id: i32) {
    let game = misc_game(game);
    game.set_mode_id(id);
    if let Some(r) = game.remote.as_mut() {
        r.game_mode = id;
    }
}

/// `ItemStack.CODEC`
fn misc_item_tag(game: &Game<'_>, stack: &ItemStack) -> horizon_core::nbt::Compound {
    let mut out = horizon_core::nbt::Compound::new();
    out.insert("id".into(), Tag::String((&*stack.item).into()));
    out.insert("count".into(), Tag::Int(stack.count as i32));
    if let Some(components) = horizon_client::item_data::encode_components_with_items(stack, game.items()) {
        out.insert("components".into(), components);
    }
    out
}

/// The held stack with another patch and count; None: none held, or the count makes it empty.
fn misc_held_with(game: &Game<'_>, patch: &horizon_core::nbt::Compound, count: i32) -> Option<ItemStack> {
    let held = game.inventory[game.selected].as_ref().filter(|_| count > 0)?;
    let (damage, extra) = horizon_client::item_data::decode_components_for_item(&held.item, Some(&Tag::Compound(patch.clone())));
    Some(ItemStack { count: count as u32, damage, extra, ..held.clone() })
}

/// Puts a stack in a hotbar slot, and `ServerboundSetCreativeModeSlotPacket`
fn misc_set_slot(game: &mut Game<'_>, slot: usize, stack: Option<ItemStack>) {
    game.inventory[slot] = stack.clone();
    game.send_creative_slot(36 + slot as i16, stack);
}

fn misc_validate(game: *mut (), patch: &horizon_core::nbt::Compound) -> Option<String> {
    let game = misc_game(game);
    let held = game.inventory[game.selected].as_ref()?;
    let stack = misc_held_with(game, patch, held.count as i32)?;
    let max = stack.max_stack_size(game.items());
    if max > 1 && stack.carries_component(game.items().get(&stack.item), "minecraft:max_damage") {
        return Some("Item cannot be both damageable and stackable".to_owned());
    }
    horizon_client::item_data::strict_contained_violation(&stack, game.items()).or_else(|| {
        (stack.count > max).then(|| format!("Item stack with stack size of {} was larger than maximum: {max}", stack.count))
    })
}

fn misc_give(game: *mut (), id: &str, components: Option<String>, count: u32, slot: Option<i32>) -> std::result::Result<(), String> {
    let game = misc_game(game);
    let input = horizon_client::command::args::ItemInput { id: id.to_owned(), tag: false, any: false, components };
    let stack = game.command_item_stack(&input, count).map_err(|e| misc_message(&e))?;
    let slot = slot.ok_or("No space in hotbar.")?;
    misc_set_slot(game, slot as usize, Some(stack));
    Ok(())
}

/// `ItemStack.CODEC`, the other way.
fn misc_stack(tag: &horizon_core::nbt::Compound) -> Option<ItemStack> {
    horizon_client::item_data::parse_stack(&horizon_client::snbt::to_snbt(&Tag::Compound(tag.clone()))).ok().flatten()
}

thread_local! {
    /// `InventoryScreen(player)` of another player: its main hand, off hand, head, chest, legs and
    /// feet, and whether they stand in for the own items right now.
    static MISC_VIEW: std::cell::RefCell<Option<(Vec<Option<ItemStack>>, bool)>> = const { std::cell::RefCell::new(None) };
}

/// Around the drawing of the inventory screen's items: the viewed player's in place of the own.
/// Clicks stay the own menu's, whose id is the same 0.
pub fn view(game: &mut Game<'_>, on: bool) {
    if game.screen != Screen::Inventory {
        return;
    }
    let Some((mut items, shown)) = MISC_VIEW.take() else { return };
    if shown != on {
        // what isn't known of the other player shows as empty
        items.resize(46, None);
        let slots = [0, 564, 560, 561, 562, 563].into_iter().chain(1..36).chain(100..104);
        for (item, slot) in items.iter_mut().zip(slots) {
            std::mem::swap(item, game.slot_mut(slot));
        }
        std::mem::swap(&mut items[45], &mut game.carried);
    }
    MISC_VIEW.set(Some((items, on)));
}

/// HEAD of `apply_packet_body`: `PacketEvent.Receive` for what modules read of packets.
pub fn received(game: &mut Game<'_>, packet: &C) {
    use mod_meteor_client::client::Received;
    // containerMenu.containerId
    let open = game.remote.as_ref().map(|r| r.menu.as_ref().map_or(0, |m| m.0));
    let mut post = |r: Received<'_>| {
        arm(game);
        let host: &mut dyn mod_api::ClientHost = &mut *game;
        mod_meteor_client::client::received(host, r);
        mod_meteor_client::client::disarm();
    };
    match packet {
        C::RemoveEntities(p) => {
            let ids: Vec<u32> = p.ids.iter().map(|&id| id as u32).collect();
            post(Received::Removed(&ids));
        }
        C::ContainerSetContent(p) if open == Some(p.container) => post(Received::Content),
        C::PlayerInfoUpdate(p) => {
            let names: Vec<String> = p.entries.iter().filter_map(|e| e.name.clone()).collect();
            post(Received::PlayersUpdated((p.actions & 1 != 0).then_some(&names)));
        }
        C::PlayerInfoRemove(p) => post(Received::PlayersRemoved(&p.uuids)),
        _ => {}
    }
}

// InventoryTweaks

fn held_id(game: &Game<'_>, hand: Hand) -> Option<String> {
    let stack = match hand {
        Hand::Off => game.offhand.as_ref(),
        _ => game.inventory[game.selected].as_ref(),
    };
    stack.map(|s| s.item.to_string())
}

fn kept(game: &mut Game<'_>, item: &str) -> bool {
    arm(game);
    let kept = mod_meteor_client::modules::misc::inventory_tweaks::put_item(item);
    mod_meteor_client::client::disarm();
    kept
}

pub fn keeps_from_frame(game: &mut Game<'_>, hand: Hand) -> bool {
    let Some(item) = held_id(game, hand) else { return false };
    let Some(pick) = game.crosshair_entity(false) else { return false };
    let Some(epoch) = game.native_lifecycle.epoch() else { return false };
    let e = mod_api::EntityRef::new(epoch, pick.id as u32);
    let kind = mod_meteor_client::utils::kind(&*game, e);
    matches!(&*kind, "minecraft:item_frame" | "minecraft:glow_item_frame") && kept(game, &item)
}

pub fn keeps_from_pot(game: &mut Game<'_>, hand: Hand) -> bool {
    if hand == Hand::Off {
        return false;
    }
    let Some(item) = held_id(game, hand) else { return false };
    let Some(hit) = game.pick() else { return false };
    let pot = mod_meteor_client::utils::block_id(&*game, hit.pos);
    pot.as_deref() == Some("minecraft:decorated_pot") && kept(game, &item)
}

thread_local! {
    /// `isBreaking`
    static BREAKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The frame's `handleKeybinds` runs, not the tick's.
    static IN_FRAME: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// What the tick's `continueAttack` is told with frame input on; None: the button itself.
pub fn tick_breaking() -> Option<bool> {
    (!IN_FRAME.get() && mod_meteor_client::modules::misc::inventory_tweaks::frame_input()).then(|| BREAKING.take())
}

/// `handleKeybinds` without its `continueAttack`, which the tick does.
struct FrameWorld<'w, 'a, 'b>(&'w mut RemoteInputWorld<'a, 'b>);

impl horizon_client::interaction_input::InteractionWorld for FrameWorld<'_, '_, '_> {
    fn pick_hit_result(&mut self) {
        self.0.pick_hit_result();
    }
    fn queued_keys(&mut self) {
        self.0.queued_keys();
    }
    fn release_hit_result(&mut self) {
        self.0.release_hit_result();
    }
    fn using_item(&self) -> bool {
        self.0.using_item()
    }
    fn release_using(&mut self) {
        self.0.release_using();
    }
    fn start_attack(&mut self) -> bool {
        self.0.start_attack()
    }
    fn start_use(&mut self, held: bool) {
        self.0.start_use(held);
    }
    fn pick(&mut self) {
        self.0.pick();
    }
    fn use_delay(&self) -> u32 {
        self.0.use_delay()
    }
    fn held_repeat_input(&mut self, attack_down: bool, use_down: bool) -> (bool, bool) {
        self.0.held_repeat_input(attack_down, use_down)
    }
    fn continue_attack(&mut self, down: bool) {
        BREAKING.set(down);
    }
}

/// The frame's `handleKeybinds`.
pub fn frame_input(game: &mut Game<'_>) {
    super::meteor_sync::sync(game);
    if !mod_meteor_client::modules::misc::inventory_tweaks::frame_input() || game.player.is_none() {
        return;
    }
    if !game.remote.as_ref().is_some_and(|r| r.loaded_sent) {
        return;
    }
    if game.screen != Screen::Playing || game.sleeping.is_some() || game.screen_over_playing() {
        // the keys were let go when the screen opened
        if game.using.is_some() {
            horizon_client::interaction_input::InteractionWorld::release_using(&mut RemoteInputWorld(game));
        }
        return;
    }
    let Some(r) = game.remote.as_mut() else { return };
    let mut input = r.input.take_queued();
    let (attack, use_item) = (game.left, game.right);
    IN_FRAME.set(true);
    input.tick(&mut FrameWorld(&mut RemoteInputWorld(game)), attack, use_item);
    IN_FRAME.set(false);
    if let Some(r) = game.remote.as_mut() {
        input.merge_queued(std::mem::take(&mut r.input));
        r.input = input;
    }
}

thread_local! {
    /// The chat of the last server while the next one is joined (`chat_keep.rs`).
    pub static KEPT_CHAT: std::cell::Cell<Option<horizon_client::chat::Chat>> = const { std::cell::Cell::new(None) };
    /// What XCarry holds: the 2x2 grid and its result (`grid_keep.rs`).
    pub static KEPT_GRID: std::cell::RefCell<Option<(Vec<Option<ItemStack>>, Option<ItemStack>)>> = const { std::cell::RefCell::new(None) };
}

// PacketCanceller, PacketLogger, ServerSpoof

thread_local! {
    /// `handle_pack_push` is called for a pack the user accepted, not the server's packet.
    pub static ACCEPTED_PACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn misc_push_pack(game: *mut (), pack: &mod_meteor_client::modules::misc::server_spoof::Pack) {
    let p = horizon_protocol::packets::configuration::ResourcePackPush {
        id: pack.id,
        url: pack.url.clone(),
        hash: pack.hash.clone(),
        required: pack.required,
        prompt: None,
    };
    ACCEPTED_PACK.set(true);
    misc_game(game).handle_pack_push(p);
    ACCEPTED_PACK.set(false);
}

/// What the connection hands over, as the packet it came as; None: cancelled. A packet that has
/// already taken effect (the end of a connection, the way back to configuration) is only shown.
pub fn arrives(event: Event) -> Option<Event> {
    use mod_meteor_client::client::packet_arrives;
    if let Event::Bundle(parts) = event {
        let parts: Vec<Event> = Vec::from(parts).into_iter().filter_map(arrives).collect();
        return Some(Event::Bundle(parts.into()));
    }
    let cancelled = {
        let see = |name: &str, data: &dyn Fn() -> String| packet_arrives(&format!("clientbound/minecraft:{name}"), data);
        match &event {
            Event::Packet(p) => {
                let names = horizon_protocol::ids::play::clientbound::NAMES;
                names.get(p.id() as usize).is_some_and(|name| see(name, &|| format!("{p:?}")))
            }
            Event::RawPayload(_) => see("custom_payload", &|| "custom payload".to_owned()),
            Event::Brand(brand) => see("custom_payload", &|| format!("BrandPayload[brand={brand}]")),
            Event::Features(all) => see("update_enabled_features", &|| format!("{all:?}")),
            Event::PackPush(p) => see("resource_pack_push", &|| format!("{p:?}")),
            Event::PackPop(id) => see("resource_pack_pop", &|| format!("{id:?}")),
            Event::ShowDialog(dialog) => see("show_dialog", &|| format!("{dialog:?}")),
            Event::ClearDialog => see("clear_dialog", &String::new),
            Event::CodeOfConduct(text) => see("code_of_conduct", &|| text.clone()),
            Event::Transfer { host, port } => see("transfer", &|| format!("{host}:{port}")),
            Event::ServerLinks(links) => see("server_links", &|| format!("{links:?}")),
            Event::DecodeError(error) => {
                mod_meteor_client::modules::misc::anti_packet_kick::caught(error);
                false
            }
            Event::Reconfiguring => {
                see("start_configuration", &String::new);
                false
            }
            Event::Disconnected { reason, from_server: true, .. } => {
                see("disconnect", &|| reason.clone());
                false
            }
            _ => false,
        }
    };
    (!cancelled).then_some(event)
}

/// True: the packet does not go, or another went in its place.
pub fn leaves(game: &Game<'_>, packet: &S) -> bool {
    use mod_meteor_client::client::{packet_leaves, watches_packets};
    use mod_meteor_client::modules::misc::server_spoof::{Payload, payload};
    if watches_packets()
        && let Some(name) = horizon_protocol::ids::play::serverbound::NAMES.get(packet.id() as usize)
        && packet_leaves(&format!("serverbound/minecraft:{name}"), &|| format!("{packet:?}"))
    {
        return true;
    }
    let S::CustomPayload(p) = packet else { return false };
    match payload(&p.channel) {
        Payload::Send => false,
        Payload::Cancel => true,
        Payload::Brand(brand) => {
            if let Some(r) = &game.remote {
                let mut w = horizon_protocol::buf::Writer::new();
                w.string(&brand);
                let mut spoofed = p.clone();
                spoofed.data = w.data;
                r.session.send(S::CustomPayload(spoofed));
            }
            true
        }
    }
}

/// `DropItemsEvent` for the modules that look at the whole stack.
pub(crate) fn misc_keeps(game: &Game<'_>, stack: &ItemStack) -> bool {
    use crate::game::api_values::TryIntoApi;
    stack.try_into_api().is_ok_and(|s| mod_meteor_client::modules::drop_item(game, &s))
}
