// The player modules' calls into the game: a support module compiled inside the game's
// `game::remote` module (horizon-mod.toml, [[native.module]] "meteor_player").
use super::*;

/// Arms both tables for a tick; `lib.rs` clears them at its end.
pub fn arm(game: &mut Game<'_>) {
    mod_meteor_client::player_ops::arm(Some((game as *mut Game<'_> as *mut (), &OPS)));
}

/// Both tables for one game event, whatever was armed around it.
pub fn during<R>(game: &mut Game<'_>, event: impl FnOnce() -> R) -> R {
    let outer = mod_meteor_client::player_ops::arm(Some((game as *mut Game<'_> as *mut (), &OPS)));
    let outer_interact =
        mod_meteor_client::interact::swap_armed(Some((game as *mut Game<'_> as *mut (), &super::meteor_native::OPS)));
    let outer_game =
        mod_meteor_client::game::swap_armed(Some((game as *mut Game<'_> as *mut (), &super::meteor_game::OPS)));
    let result = event();
    mod_meteor_client::game::swap_armed(outer_game);
    mod_meteor_client::interact::swap_armed(outer_interact);
    mod_meteor_client::player_ops::arm(outer);
    result
}

/// AutoRespawn, at the head of `set_screen(Dead)`.
pub fn death_screen(game: &mut Game<'_>) -> std::ops::ControlFlow<()> {
    use mod_meteor_client::modules::player::auto_respawn::{Answer, death_screen};
    let (Some(at), Some(level)) =
        (game.player.as_ref().map(|p| [p.position.x, p.position.y, p.position.z]), game.remote.as_ref().map(|r| r.level.clone()))
    else {
        return std::ops::ControlFlow::Continue(());
    };
    match death_screen(at, &level) {
        Answer::Open => return std::ops::ControlFlow::Continue(()),
        Answer::Respawn => {
            let _ = game.respawn_player();
        }
        Answer::Refuse => {}
    }
    std::ops::ControlFlow::Break(())
}

/// `MultiPlayerGameModeMixin.onStartDestroyBlock`'s SpeedMine half; true when the block went at once.
pub fn instamine(game: &mut Game<'_>, pos: [i32; 3], face: [i32; 3]) -> bool {
    use horizon_protocol::packets::play::{PlayerAction, Serverbound};
    let state = game.world.block(pos[0], pos[1], pos[2]);
    let name = game.res.facts().get(state).name.to_string();
    if !mod_meteor_client::modules::player::speed_mine::instamine(&name) || game.destroy_progress(pos) <= 0.5 {
        return false;
    }
    // destroyBlock(pos), outside any prediction: nothing brings the block back on an ack
    if !game.remote_break_restricted(pos) && game.res.items().can_destroy_block(game.held(), game.creative) {
        let before = game.remote.as_ref().map(|r| r.predictions.clone());
        let mining = game.mining.take();
        game.predict_break(pos, state, 0);
        game.mining = mining;
        if let (Some(r), Some(before)) = (game.remote.as_mut(), before) {
            r.predictions = before;
        }
    }
    for action in [0, 2 + 1] {
        let sequence = game.next_sequence();
        game.send(Serverbound::PlayerAction(PlayerAction { action, pos, direction: face_direction(face), sequence }));
    }
    true
}

/// `PlayerMixin.onGetBlockBreakingSpeed`.
pub fn break_speed(game: &Game<'_>, state: horizon_world::registry::BlockStateId, speed: f32) -> f32 {
    let block = &game.res.facts().get(state).name;
    let Some(modifier) = mod_meteor_client::modules::player::speed_mine::modifier(block) else { return speed };
    let changed = (f64::from(speed) * modifier) as f32;
    let Some(hit) = game.pick() else { return changed };
    // calcBlockBreakingDelta2
    let facts = game.res.facts().get(game.world.block(hit.pos[0], hit.pos[1], hit.pos[2]));
    let correct = !facts.requires_tool || game.items().correct_for_drops(game.stack_in(game.selected), &facts.name);
    let delta = |speed: f32| {
        if facts.hardness == -1.0 { 0.0 } else { speed / facts.hardness / if correct { 30.0 } else { 100.0 } }
    };
    let insta = |speed: f32| game.creative || delta(speed) >= 1.0;
    if modifier < 1.0 || insta(speed) == insta(changed) { changed } else { 0.9 / delta(1.0) }
}

/// SpeedMine's grim bypass (`PacketEvent.Send`): an abort of the block above goes out first.
pub fn sending(game: &Game<'_>, packet: &horizon_protocol::packets::play::Serverbound) {
    use horizon_protocol::packets::play::{PlayerAction, Serverbound};
    if matches!(packet, Serverbound::SetCarriedItem(_)) {
        mod_meteor_client::modules::player::middle_click_extra::carried_sent();
    }
    if let Serverbound::PlayerAction(p) = packet
        && p.action == 3
        && mod_meteor_client::modules::player::speed_mine::grim_bypass()
    {
        game.send_play(Serverbound::PlayerAction(PlayerAction {
            action: 2,
            pos: [p.pos[0], p.pos[1] + 1, p.pos[2]],
            direction: p.direction,
            sequence: 0,
        }));
    }
}

/// NoStatusEffects: the effects as `hasEffect` shows them, or None when nothing is blocked.
pub fn shown_effects(
    effects: &horizon_client::effects::PlayerEffects,
) -> Option<horizon_client::effects::PlayerEffects> {
    use mod_meteor_client::modules::player::no_status_effects::{active, should_block};
    (active() && effects.list.iter().any(|e| should_block(e.id))).then(|| {
        let mut shown = effects.clone();
        shown.list.retain(|e| !should_block(e.id));
        shown
    })
}

/// `MultiPlayerGameModeMixin.useItemOn` and `onInteract`: true when a module refuses the use.
pub fn interacting(game: &mut Game<'_>, entity: bool, hand: Hand) -> bool {
    let offhand = hand == Hand::Off;
    if entity {
        let Some(pick) = game.crosshair_entity(false) else { return false };
        let Some(e) = game.native_lifecycle.epoch().map(|epoch| mod_api::EntityRef::new(epoch, pick.id as u32)) else {
            return false;
        };
        let host: *const Game<'_> = game;
        // SAFETY: the modules only read the game here, as they do from any other hook's host.
        return during(game, || mod_meteor_client::modules::interact_entity(unsafe { &*host }, e, offhand));
    }
    let Some(hit) = game.pick() else { return false };
    let offhand = offhand || game.held().is_none();
    during(game, || mod_meteor_client::modules::interact_block(hit.pos, offhand))
}

/// `InteractItemEvent`, at the head of `remote_use_item`.
pub fn interact_item(game: &mut Game<'_>, hand: Hand) -> bool {
    let host: *const Game<'_> = game;
    // SAFETY: as in `interacting`; what the modules send goes through the armed game.
    during(game, || mod_meteor_client::modules::interact_item(unsafe { &*host }, hand == Hand::Off))
}

/// `DoItemUseEvent`, before the hands are asked.
pub fn item_use(game: &mut Game<'_>) -> bool {
    let Some((eye, look)) = game.aim() else { return false };
    let host: *const Game<'_> = game;
    // SAFETY: as in `interacting`.
    during(game, || mod_meteor_client::modules::item_use(unsafe { &*host }, eye, look))
}

/// The item in use was let go, or used up.
pub fn using_ended(game: &mut Game<'_>) {
    let host: *mut Game<'_> = game;
    // SAFETY: the modules reach the game one call at a time.
    during(game, || mod_meteor_client::modules::using_ended(unsafe { &mut *host }));
}

/// NoMiningTrace: whether the entity in the crosshair gives way to the block behind it.
pub fn traced(game: &Game<'_>, attacking: bool) -> bool {
    if game.entity_reach_override.get().is_some() || !mod_meteor_client::modules::is_active("no-mining-trace") {
        return false;
    }
    game.crosshair_entity_with_mob(attacking, || game.mob_hit()).is_some_and(|pick| gives_way(game, pick.id))
}

/// `canWork(entity)` with a block hit behind it.
pub fn gives_way(game: &Game<'_>, id: i32) -> bool {
    use mod_meteor_client::modules::player::no_mining_trace::can_work;
    let pickaxe = |s: Option<&ItemStack>| s.is_some_and(|s| game.items().item_in_tag("minecraft:pickaxes", &s.item));
    can_work(
        || pickaxe(game.held()) || pickaxe(game.offhand.as_ref()),
        || {
            let host: &dyn mod_api::ClientHost = game;
            game.native_lifecycle
                .epoch()
                .map(|epoch| mod_meteor_client::utils::kind(host, mod_api::EntityRef::new(epoch, id as u32)))
                .unwrap_or_default()
        },
    ) && game.pick().is_some()
}

thread_local! {
    /// `destroy_delay` as `remote_mining` began, when a break may set it; and `modifyBlockBreakingDelta` ran.
    static MINING: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
    static PREVENTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static DESTROYING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static LOOK: std::cell::Cell<Option<(f32, f32)>> = const { std::cell::Cell::new(None) };
}

/// Horizon sets `destroy_delay = 5` in the middle of `remote_mining`, where Java's mixin wraps the
/// store. A mark no break leaves tells afterwards whether it did.
pub fn mining_start(game: &mut Game<'_>, start: bool) {
    MINING.set(None);
    PREVENTED.set(false);
    if !mod_meteor_client::modules::is_active("break-delay") {
        return;
    }
    if let Some(r) = game.remote.as_mut() {
        if start {
            MINING.set(Some(r.destroy_delay));
            r.destroy_delay = u32::MAX;
        } else if r.destroy_delay == 0 {
            MINING.set(Some(0));
        }
    }
}

pub fn insta_break_prevented() {
    PREVENTED.set(true);
}

pub fn mining_end(game: &mut Game<'_>) {
    use mod_meteor_client::modules::player::break_delay::cooldown;
    let Some(before) = MINING.take() else { return };
    if let Some(r) = game.remote.as_mut() {
        if r.destroy_delay == u32::MAX {
            r.destroy_delay = before;
        } else if r.destroy_delay == 5 {
            r.destroy_delay = cooldown(5);
        }
        if PREVENTED.take() {
            r.destroy_delay = cooldown(r.destroy_delay);
        }
    }
}

/// Multitask: startUseItem's `isDestroying()` check sees no dig; `native_interaction`, the next
/// step, shows it again.
pub fn hide_destroying(game: &mut Game<'_>) {
    if mod_meteor_client::modules::player::multitask::active()
        && let Some(r) = game.remote.as_mut()
    {
        DESTROYING.set(std::mem::take(&mut r.is_destroying));
    }
}

pub fn show_destroying(game: &mut Game<'_>) {
    if DESTROYING.take()
        && let Some(r) = game.remote.as_mut()
    {
        r.is_destroying = true;
    }
}

/// NoRotate: the look before a position packet, and back again after it.
pub fn keep_look(game: &mut Game<'_>) {
    let on = mod_meteor_client::modules::player::no_rotate::active() && game.player.is_some();
    LOOK.set(on.then(|| (game.yaw, game.pitch)));
}

pub fn restore_look(game: &mut Game<'_>) {
    let Some((yaw, pitch)) = LOOK.take() else { return };
    game.yaw = yaw + 0.000001;
    game.pitch = pitch + 0.000001;
    if let Some(m) = game.player_model.as_mut() {
        (m.head_yaw, m.body_yaw) = (yaw, yaw);
    }
}

static OPS: mod_meteor_client::player_ops::Ops = mod_meteor_client::player_ops::Ops {
    start_use: |g| game(g).remote_use(mod_api::InteractionAttempt::Press),
    start_attack: |g| {
        game(g).remote_start_attack();
    },
    set_key: |g, key, down| {
        let _ = game(g).set_mapping_down(key, down);
    },
    key_down,
    miss_time: |g| game(g).clicks.miss_time,
    set_miss_time: |g, ticks| game(g).clicks.miss_time = ticks,
    use_item: |g, off| {
        let game = game(g);
        game.remote_send_carried();
        game.remote_use_item(if off { Hand::Off } else { Hand::Main })
    },
    selected: |g| game(g).selected as u8,
    creative: |g| game(g).creative,
    food_level: |g| game(g).player.as_ref().map_or(20, |p| p.health.food.food as i32),
    effect: |g, id| {
        let e = game(g).potions.effects.get(id.strip_prefix("minecraft:").unwrap_or(id))?;
        Some((e.duration, e.amplifier, e.show_icon))
    },
    block_name: |g, pos| {
        let game = game(g);
        let state = game.world.block(pos[0], pos[1], pos[2]);
        game.res.facts().get(state).name.to_string()
    },
    block_in_tag: |g, tag, block| game(g).items().block_in_tag(tag, block),
    item_in_tag: |g, tag, item| game(g).items().item_in_tag(tag, item),
    tool_facts,
    add_effect: |g, id, duration, amplifier| {
        if let Some(def) = horizon_client::brewing::effect(id) {
            let mut e = horizon_client::effects::EffectInstance::from_def(def, duration, amplifier);
            (e.ambient, e.visible, e.show_icon) = (false, false, false);
            game(g).potions.effects.add(e);
        }
    },
    remove_effect: |g, id| {
        let id = id.strip_prefix("minecraft:").unwrap_or(id);
        game(g).potions.effects.list.retain(|e| e.id != id);
    },
    set_destroy_progress: |g, progress| {
        if let Some(d) = game(g).remote.as_mut().and_then(|r| r.destroying.as_mut()) {
            d.2 = progress;
        }
    },
    set_body_yaw: |g, yaw| {
        if let Some(m) = game(g).player_model.as_mut() {
            (m.head_yaw, m.body_yaw) = (yaw, yaw);
        }
    },
    moving: |g| game(g).player.as_ref().is_some_and(|p| p.applied_input != [0.0; 2]),
};

fn game<'a>(ptr: *mut ()) -> &'a mut Game<'a> {
    // SAFETY: `ptr` is the `Game` a mixin was given for the call it is armed in.
    unsafe { &mut *(ptr as *mut Game<'a>) }
}

fn key_down(ptr: *mut (), key: &str) -> bool {
    let game = game(ptr);
    match key {
        "key.attack" => game.left,
        "key.use" => game.right,
        _ => false,
    }
}

fn tool_facts(ptr: *mut (), slot: u8, block: &str) -> Option<mod_meteor_client::player_ops::ToolFacts> {
    let game = game(ptr);
    let stack = game.stack_in(usize::from(slot))?;
    let items = game.items();
    let info = items.get(&stack.item);
    let tagged = |tag: &str| items.item_in_tag(tag, &stack.item);
    Some(mod_meteor_client::player_ops::ToolFacts {
        item: stack.item.to_string(),
        damage: stack.effective_damage(info),
        max_damage: stack.max_damage(info),
        correct: items.correct_for_drops(Some(stack), block),
        speed: items.mining_speed(Some(stack), block),
        enchantments: stack.crafting_enchantments().iter().map(|(id, level)| (id.to_string(), *level)).collect(),
        digger: ["axes", "hoes", "pickaxes", "shovels"].iter().any(|t| tagged(&format!("minecraft:{t}"))),
    })
}

/// `new FakePlayerEntity(mc.player, name, health, copyInv)` and `spawn()`: a player from the game's own
/// packets, applied here and never sent, with what they would round put right after.
pub fn spawn_fake(game: &mut Game<'_>, id: i32, name: &str, health: f32, copy_inv: bool) -> Option<i32> {
    use horizon_protocol::{entity_data::Value, packets::play};
    let (position, yaw, pitch, pose) = {
        let p = game.player.as_ref()?;
        (p.position, p.yaw, p.pitch, p.pose)
    };
    let (head, body) = game.player_model.as_ref().map_or((yaw, yaw), |m| (m.head_yaw, m.body_yaw));
    let bits = || (mod_meteor_client::utils::random() * f64::from(u32::MAX)) as u128;
    let uuid = (bits() << 96 | bits() << 64 | bits() << 32 | bits()) & !(0xF000 << 64) & !(0xC << 60) | 0x4000 << 64 | 0x8 << 60;
    let r = game.remote.as_mut()?;
    let kind = r.builtin.get("minecraft:entity_type")?.id("minecraft:player")?;
    // getPlayerInfo() is the own entry: its skin, and no entry of its own in the list
    let me = r.profile;
    let own = r.tab_players.get(&me).cloned()?;
    r.tab_players.insert(uuid, own);
    r.players.insert(uuid, name.to_owned());
    let added = game.apply_packet_body(play::Clientbound::AddEntity(play::AddEntity {
        id,
        uuid,
        kind,
        position: [position.x, position.y, position.z],
        velocity: [0.0; 3],
        pitch: 0,
        yaw: 0,
        head_yaw: 0,
        data: 0,
    }));
    if let Some(r) = game.remote.as_mut() {
        r.tab_players.remove(&uuid);
        r.players.remove(&uuid);
        r.seen_players.remove(&uuid);
    }
    added.ok()?;
    if let Some(m) = game.mob_index.get_mut(&mut game.mobs, id as u32) {
        (m.yaw, m.previous_yaw) = (yaw, yaw);
        (m.head_pitch, m.previous_head_pitch) = (pitch, pitch);
        (m.head_yaw, m.previous_head_yaw) = (head, head);
        (m.body_yaw, m.previous_body_yaw) = (body, body);
    }
    // getAttributes().assignAllValues: what every attribute comes to
    let names: Vec<String> = game
        .player
        .as_ref()
        .map(|p| p.attributes.instances().map(|(_, key, _)| key.name().to_owned()).collect())
        .unwrap_or_default();
    let mut values = Vec::new();
    for name in &names {
        let base = game.own_attribute_body(name);
        let attribute = game.remote.as_ref().and_then(|r| r.builtin.get("minecraft:attribute")?.id(name));
        if let (Some(base), Some(attribute)) = (base, attribute) {
            values.push(play::AttributeSnapshot { attribute, base, modifiers: Vec::new() });
        }
    }
    let mut most = |name: &str, or: f64| game.own_attribute_body(name).unwrap_or(or) as f32;
    let (most_health, most_absorption) = (most("minecraft:max_health", 20.0), most("minecraft:max_absorption", 0.0));
    // the own attribute map only holds what was touched; without this one a player's maximum is 0
    let attribute = game.remote.as_ref().and_then(|r| r.builtin.get("minecraft:attribute")?.id("minecraft:max_health"));
    if let Some(attribute) = attribute.filter(|a| values.iter().all(|v| v.attribute != *a)) {
        values.push(play::AttributeSnapshot { attribute, base: f64::from(most_health), modifiers: Vec::new() });
    }
    let absorption = if health <= 20.0 { 0.0 } else { (health - 20.0).clamp(0.0, most_absorption) };
    let data = vec![
        (6, 0, Value::Id(pose.id())),
        (9, 0, Value::Float(health.clamp(0.0, most_health))),
        // a new player's skin layers are off
        (16, 0, Value::Byte(0)),
        (17, 0, Value::Float(absorption)),
    ];
    let _ = game.apply_packet_body(play::Clientbound::UpdateAttributes(play::UpdateAttributes { id, values }));
    let _ = game.apply_packet_body(play::Clientbound::SetEntityData(play::SetEntityData { id, values: data }));
    if copy_inv {
        let armor = game.armor.clone();
        let hands = [game.inventory[game.selected].clone(), game.offhand.clone()];
        // a stack still as the server sent it goes out as those bytes, which only a real send reads again
        let network = |s: &Option<horizon_client::items::ItemStack>| {
            let mut sent = game.to_network(s)?;
            if let Some((added, removed)) =
                sent.wire.0.as_ref().and_then(|w| horizon_protocol::item::WirePatch::decode(w).ok())
            {
                (sent.added, sent.removed) = (added, removed);
                sent.wire = Default::default();
            }
            Some(sent)
        };
        // EquipmentSlot: feet, legs, chest, head
        let slots = hands.iter().chain(armor.iter().rev()).enumerate().map(|(i, s)| (i as u8, network(s))).collect();
        let _ = game.apply_packet_body(play::Clientbound::SetEquipment(play::SetEquipment { id, slots }));
    }
    Some(id)
}

/// What `skins_start` took out: the account's textures, the profiles' and the level players'; and the
/// resolved skins as they were.
struct HiddenSkins {
    account: OwnProfile,
    profiles: Vec<(u128, StoredTextures)>,
    level: Vec<(i32, StoredTextures)>,
    skins: HashMap<u128, String>,
    revision: u64,
}

thread_local! {
    static HIDDEN_SKINS: std::cell::RefCell<Option<HiddenSkins>> = const { std::cell::RefCell::new(None) };
}

/// `PlayerInfoMixin.onGetTexture`: every profile of the own name gets its default skin, the whole of it.
pub fn skins_start(game: &mut Game<'_>) {
    if !mod_meteor_client::modules::player::name_protect::skin_protect() {
        return;
    }
    let Some(r) = game.remote.as_mut() else { return };
    let user = mod_meteor_client::gui::multiplayer::user();
    let own = |uuid: &u128, r: &Remote| *uuid == r.profile || r.players.get(uuid).is_some_and(|n| *n == user);
    let profiles: Vec<u128> = r.skin_textures.keys().filter(|u| own(u, r)).copied().collect();
    let level: Vec<i32> =
        r.level_players.iter().filter(|(id, u)| own(u, r) || r.level_player_names.get(id) == Some(&user)).map(|(id, _)| *id).collect();
    let hidden = HiddenSkins {
        account: std::mem::replace(&mut r.own_profile, OwnProfile::Done(None)),
        profiles: profiles.into_iter().filter_map(|u| Some((u, r.skin_textures.remove(&u)?))).collect(),
        level: level.into_iter().filter_map(|id| Some((id, r.level_player_textures.remove(&id)?))).collect(),
        skins: r.skins.clone(),
        revision: r.skins_revision,
    };
    HIDDEN_SKINS.set(Some(hidden));
}

pub fn skins_end(game: &mut Game<'_>) {
    if let (Some(hidden), Some(r)) = (HIDDEN_SKINS.take(), game.remote.as_mut()) {
        r.own_profile = hidden.account;
        r.skin_textures.extend(hidden.profiles);
        r.level_player_textures.extend(hidden.level);
        // the launcher's skin for an offline name was not among them
        r.skins.remove(&r.profile);
        if r.skins == hidden.skins {
            r.skins_revision = hidden.revision;
        }
        let skin = horizon_client::tab_list::default_skin(r.profile);
        let slim = skin.contains("/slim/");
        let kind = game.player_model.as_ref().filter(|m| m.skin.as_deref() != Some(skin)).map(|m| m.kind.clone());
        let skin_3d = kind.as_ref().map(|kind| game.skin_3d_model(kind, skin, slim));
        if let Some(m) = game.player_model.as_mut() {
            m.cape = None;
            if let Some(skin_3d) = skin_3d {
                (m.skin, m.slim, m.skin_3d) = (Some(skin.to_owned()), slim, skin_3d);
            }
        }
    }
    let fakes = mod_meteor_client::fakes::ids();
    if fakes.is_empty() {
        return;
    }
    let Some((skin, slim, skin_3d)) = game.player_model.as_ref().map(|m| (m.skin.clone(), m.slim, m.skin_3d.clone())) else { return };
    for id in fakes {
        if let Some(m) = game.mob_index.get_mut(&mut game.mobs, id) {
            // its cape is a skin layer, and those are off
            (m.skin, m.slim, m.skin_3d, m.cape) = (skin.clone(), slim, skin_3d.clone(), None);
        }
    }
}

/// What the layers of a player's renderer add to `DrawContext::entity`'s model: armour, cape, wings, held
/// and head items. As `draw_player_preview` does for the inventory.
pub fn worn(game: &Game<'_>, mob: &horizon_client::mobs::Mob, out: &mut Vec<horizon_client_render::render_geometry::Vertex>) {
    use horizon_client::mobs::render;
    if &*mob.kind.id != "minecraft:player" || !render::layers_shown(mob) {
        return;
    }
    let (own, light) = (mob.id as i32 == game.own_entity_id(), 240 | 240 << 8);
    let camera = glam::DVec3::new(mob.position.x, mob.position.y, mob.position.z);
    let atlas = &game.gui.atlas;
    let lookup = |name: &str| atlas.sprites.get(name).map(|r| [r.u0, r.v0, r.u1, r.v1]);
    let armor = if own { game.player_armor_layers() } else { game.worn_armor_layers(mob) };
    render::render_layers(mob, 1.0, camera, &lookup, light, game.res.mob_data(), &Default::default(), &armor, None, out);
    let chest = if own {
        game.armor[1].as_ref().map(|s| &*s.item)
    } else {
        mob.extra.slot_id(horizon_items::equipment::CHEST)
    };
    if !mob.is_invisible() {
        game.player_cape_geometry(mob, chest, camera, 1.0, light, out);
    }
    game.player_elytra_geometry(mob, chest, camera, 1.0, light, out);
    game.held_item_geometry(mob, camera, 1.0, light, false, None, out);
    game.head_item_geometry(mob, camera, 1.0, light, false, out);
}
