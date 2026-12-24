// Meteor's calls into the game: a support module compiled inside the game's `game::remote` module
// (horizon-mod.toml, [[native.module]] "meteor"). Each function is the game's own counterpart of a
// `MultiPlayerGameMode` call; `OPS` hands them to mod_meteor_client::interact.
use super::*;

/// HEAD of the client tick's mod dispatch: the table is good until that tick's hook ends.
pub fn arm(game: &mut Game<'_>) {
    mod_meteor_client::interact::arm(game as *mut Game<'_> as *mut (), &OPS);
    super::meteor_game::arm(game);
}

/// HEAD of an event between ticks that may switch a module: good until that event's hook ends.
pub fn arm_event(game: &mut Game<'_>) {
    if mod_meteor_client::game::event_begins() {
        arm(game);
        super::meteor_player::arm(game);
    }
}

pub static OPS: mod_meteor_client::interact::Ops = mod_meteor_client::interact::Ops {
    start_destroy: meteor_start_destroy,
    continue_destroy: meteor_continue_destroy,
    stop_destroy: meteor_stop_destroy,
    is_destroying: meteor_is_destroying,
    swing_client: meteor_swing_client,
    swing_packet: meteor_swing_packet,
    use_item_on: meteor_use_item_on,
    destroy_progress: meteor_destroy_progress,
    reset_destroy_delay: meteor_reset_destroy_delay,
    set_night_vision: meteor_set_night_vision,
    smooth_camera: meteor_smooth_camera,
    set_smooth_camera: meteor_set_smooth_camera,
    destroy_action: meteor_destroy_action,
    use_packet: meteor_use_packet,
    break_state: meteor_break_state,
    select_slot: meteor_select_slot,
    interact_entity: meteor_interact_entity,
    sheared: meteor_sheared,
    menu_data: meteor_menu_data,
    in_recipe_set: meteor_in_recipe_set,
    tool: meteor_tool,
    break_delta: meteor_break_delta,
    motion: meteor_motion,
    set_position: meteor_set_position,
    use_item: meteor_use_item,
    release_item: meteor_release_item,
    using_item: meteor_using_item,
    crystals: meteor_crystals,
    items_in_water: meteor_items_in_water,
    local_server: meteor_local_server,
    weather: meteor_weather,
    mob_flags: meteor_mob_flags,
    clock: meteor_clock,
};

fn meteor_clock(ptr: *mut (), set: Option<(i64, f32)>) -> Option<i64> {
    let game = meteor_game(ptr);
    let remote = game.remote.as_mut()?;
    let id = remote.default_clock?;
    let clock = remote.clocks.get_mut(&id)?;
    let before = clock.total_ticks;
    if let Some((total, rate)) = set {
        clock.total_ticks = total;
        clock.partial_tick = 0.0;
        clock.rate = rate;
        game.world.day_time = total;
        game.sky_darken_memo.set(None);
    }
    Some(before)
}

fn meteor_mob_flags(ptr: *mut (), id: u32) -> Option<mod_meteor_client::interact::MobFlags> {
    meteor_game(ptr).mobs.iter().find(|m| m.id == id).map(|m| mod_meteor_client::interact::MobFlags {
        creepy: m.species() == horizon_client::mobs::Species::Enderman && m.extra.flag,
        fire_immune: horizon_client::mobs::spawn_rules::fire_immune(m.species()),
        in_powder_snow: m.in_powder_snow,
        no_physics: m.no_physics,
    })
}

fn meteor_weather(ptr: *mut (), set: Option<(f32, f32)>) -> (f32, f32) {
    let w = &mut meteor_game(ptr).world.weather;
    let before = (w.rain_level.1, w.thunder_level.1);
    if let Some((rain, thunder)) = set {
        w.rain_level = (rain, rain);
        w.thunder_level = (thunder, thunder);
    }
    before
}

fn meteor_local_server(ptr: *mut ()) -> bool {
    meteor_game(ptr).integrated.is_some()
}

fn meteor_items_in_water(ptr: *mut ()) -> Vec<u32> {
    meteor_game(ptr).dropped.iter().filter(|i| i.was_touching_water).map(|i| i.id as u32).collect()
}

fn meteor_crystals(ptr: *mut ()) -> Vec<(u32, [f64; 3])> {
    meteor_game(ptr).crystals.iter().map(|c| (c.id as u32, [c.position.x, c.position.y, c.position.z])).collect()
}

fn meteor_motion(ptr: *mut ()) -> Option<([f64; 3], [f64; 3])> {
    let p = meteor_game(ptr).player.as_ref()?;
    Some(([p.position.x, p.position.y, p.position.z], [p.velocity.x, p.velocity.y, p.velocity.z]))
}

fn meteor_set_position(ptr: *mut (), at: [f64; 3]) {
    if let Some(p) = meteor_game(ptr).player.as_mut() {
        p.position = Vec3::new(at[0], at[1], at[2]);
        p.velocity = Vec3::new(0.0, 0.0, 0.0);
    }
}

fn meteor_use_item(ptr: *mut ()) {
    let game = meteor_game(ptr);
    if game.using.is_none() {
        game.remote_use_item(Hand::Main);
    }
}

fn meteor_release_item(ptr: *mut ()) {
    meteor_game(ptr).release_remote_use();
}

fn meteor_using_item(ptr: *mut ()) -> bool {
    meteor_game(ptr).using.is_some()
}

fn meteor_tool(ptr: *mut (), slot: u8, pos: [i32; 3]) -> (bool, f32) {
    let game = meteor_game(ptr);
    let state = game.world.block(pos[0], pos[1], pos[2]);
    let name = game.res.facts().get(state).name.clone();
    let stack = game.stack_in(usize::from(slot.min(35)));
    (game.items().correct_for_drops(stack, &name), game.items().mining_speed(stack, &name))
}

fn meteor_break_delta(ptr: *mut (), slot: u8, pos: [i32; 3]) -> f32 {
    let game = meteor_game(ptr);
    let held = game.selected;
    game.selected = usize::from(slot.min(8));
    let delta = game.destroy_progress(pos);
    game.selected = held;
    delta
}

fn meteor_menu_data(ptr: *mut ()) -> Option<[i32; 4]> {
    let game = meteor_game(ptr);
    match game.container.and_then(|key| game.world.block_entities.get(&key))? {
        BlockEntity::Furnace(f) => Some([f.lit_remaining, f.lit_total, f.cooking_timer, f.cooking_total]),
        BlockEntity::Brewing(b) => Some([b.brew_time, b.fuel, b.total_brew_time, b.total_fuel]),
        _ => None,
    }
}

fn meteor_in_recipe_set(ptr: *mut (), set: &str, item: &str) -> bool {
    let game = meteor_game(ptr);
    let (Some(r), Some(sets)) = (game.remote.as_ref(), game.recipe_ui.server_properties.sets.as_ref()) else { return false };
    sets.get(set).is_some_and(|ids| {
        ids.iter().any(|&id| {
            r.builtin.get("minecraft:item").and_then(|n| n.name(id)).or_else(|| r.registries.name("minecraft:item", id)) == Some(item)
        })
    })
}

fn meteor_select_slot(ptr: *mut (), slot: u8) {
    let game = meteor_game(ptr);
    game.selected = usize::from(slot.min(8));
    game.remote_send_carried();
}

fn meteor_interact_entity(ptr: *mut (), id: u32, offhand: bool, location: [f64; 3], secondary: bool) {
    let game = meteor_game(ptr);
    game.remote_send_carried();
    game.send(horizon_protocol::packets::play::Serverbound::Interact(horizon_protocol::packets::play::Interact {
        id: id as i32,
        hand: offhand.into(),
        location,
        secondary,
    }));
}

fn meteor_sheared(ptr: *mut (), id: u32) -> bool {
    meteor_game(ptr).mobs.iter().any(|m| m.id == id && m.extra.sheared)
}

fn meteor_break_state(ptr: *mut ()) -> mod_meteor_client::interact::BreakState {
    let game = meteor_game(ptr);
    let own = game
        .remote
        .as_ref()
        .filter(|r| r.is_destroying)
        .and_then(|r| r.destroying)
        .filter(|(_, _, progress)| *progress > 0.0)
        .map(|(pos, _, progress)| (pos, progress));
    let cracks = game.destroying.values().map(|(pos, stage, _)| (*pos, *stage)).collect();
    mod_meteor_client::interact::BreakState { own, cracks }
}

fn meteor_game<'a>(ptr: *mut ()) -> &'a mut Game<'a> {
    // SAFETY: `ptr` is the `Game` the tick mixin was given (`&mut *self`) for the call it is armed in.
    unsafe { &mut *(ptr as *mut Game<'a>) }
}

/// Acts on the named block, as the game's own `Game::forced_hit`.
fn meteor_at<R>(game: &mut Game<'_>, hit: crate::game::Hit, f: impl FnOnce(&mut Game<'_>) -> R) -> R {
    let before = game.forced_hit.replace(hit);
    let result = f(game);
    game.forced_hit = before;
    result
}

fn meteor_face_hit(pos: [i32; 3], face: [i32; 3]) -> crate::game::Hit {
    let centre = |c: i32, f: i32| f64::from(c) + 0.5 + f64::from(f) * 0.5;
    crate::game::Hit { pos, face, point: [centre(pos[0], face[0]), centre(pos[1], face[1]), centre(pos[2], face[2])], inside: false }
}

fn meteor_start_destroy(ptr: *mut (), pos: [i32; 3], face: [i32; 3]) -> bool {
    meteor_at(meteor_game(ptr), meteor_face_hit(pos, face), |g| g.remote_mining(true))
}

fn meteor_continue_destroy(ptr: *mut (), pos: [i32; 3], face: [i32; 3]) -> bool {
    meteor_at(meteor_game(ptr), meteor_face_hit(pos, face), |g| {
        g.remote_send_carried();
        g.remote_mining(false)
    })
}

fn meteor_stop_destroy(ptr: *mut ()) {
    let game = meteor_game(ptr);
    if game.stop_remote_mining() {
        game.mining = None;
    }
}

fn meteor_is_destroying(ptr: *mut ()) -> bool {
    meteor_game(ptr).mining.is_some()
}

/// `LocalPlayer.swing` without its packet.
fn meteor_swing_client(ptr: *mut ()) {
    let game = meteor_game(ptr);
    game.try_swing_hand(game.hand, SwingAnimation::DEFAULT);
}

fn meteor_swing_packet(ptr: *mut ()) {
    meteor_game(ptr).send(horizon_protocol::packets::play::Serverbound::Punch(horizon_protocol::packets::Empty));
}

fn meteor_use_item_on(ptr: *mut (), pos: [i32; 3], face: [i32; 3], point: [f64; 3], inside: bool, offhand: bool) -> bool {
    let hit = crate::game::Hit { pos, face, point, inside };
    meteor_at(meteor_game(ptr), hit, |g| g.remote_use_item_on(if offhand { Hand::Off } else { Hand::Main }))
}

fn meteor_destroy_progress(ptr: *mut (), pos: [i32; 3]) -> f32 {
    meteor_game(ptr).destroy_progress(pos)
}

fn meteor_reset_destroy_delay(ptr: *mut ()) {
    if let Some(r) = meteor_game(ptr).remote.as_mut() {
        r.destroy_delay = 0;
    }
}

fn meteor_destroy_action(ptr: *mut (), pos: [i32; 3], face: [i32; 3], action: u8) {
    let game = meteor_game(ptr);
    let sequence = game.next_sequence();
    game.send(horizon_protocol::packets::play::Serverbound::PlayerAction(horizon_protocol::packets::play::PlayerAction {
        action: action.into(),
        pos,
        direction: face_direction(face),
        sequence,
    }));
}

fn meteor_use_packet(ptr: *mut (), pos: [i32; 3], face: [i32; 3], cursor: [f32; 3]) {
    let game = meteor_game(ptr);
    let sequence = game.next_sequence();
    game.send(horizon_protocol::packets::play::Serverbound::UseItemOn(horizon_protocol::packets::play::UseItemOn {
        hand: 0,
        pos,
        face: face_direction(face).into(),
        cursor,
        inside: false,
        world_border: false,
        sequence,
    }));
}

fn meteor_set_night_vision(ptr: *mut (), on: bool) {
    let game = meteor_game(ptr);
    if on {
        if let Some(def) = horizon_client::brewing::effect("night_vision") {
            game.potions.effects.add(horizon_client::effects::EffectInstance::new(def.id, 420, 0));
        }
    } else if game.potions.effects.get("night_vision").is_some() {
        let Some(id) = game.remote.as_ref().map(|r| r.entity_id) else { return };
        game.remote_remove_effect(&horizon_protocol::packets::play::RemoveMobEffect { id, effect: 15 });
    }
}

fn meteor_smooth_camera(ptr: *mut ()) -> bool {
    meteor_game(ptr).smooth_camera
}

fn meteor_set_smooth_camera(ptr: *mut (), on: bool) {
    meteor_game(ptr).smooth_camera = on;
}
