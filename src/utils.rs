//! The parts of `utils.entity.EntityUtils`, `utils.player.PlayerUtils` and `utils.render`
//! (`NametagUtils`, `RenderUtils.center`) that modules share.
use crate::renderer::{rgba, Color};
use mod_api::{Camera, ClientHost, EntityRef, MobCategory, WorldRenderView};

/// `Level.entitiesForRendering()`: everything the client has, the player included. Horizon's own list
/// leaves out some kinds (end crystals among them), so the ones the server has added are asked for as well.
pub fn entities(host: &dyn ClientHost) -> Vec<EntityRef> {
    let Some(level) = host.client_session().client_level() else { return Vec::new() };
    let mut list = level.entities_in(host, [-3.2e7, -4096.0, -3.2e7], [3.2e7, 4096.0, 3.2e7]).unwrap_or_default();
    let known: std::collections::HashSet<u32> = list.iter().map(|e| e.id()).collect();
    let more = crate::mobs::spawned_ids().into_iter().filter(|id| !known.contains(id));
    list.extend(more.filter_map(|id| host.entity(id)).filter(|e| e.position(host).is_some()));
    list
}

/// The entities whose box meets the one from `low` to `high` (`Level.getEntities`).
pub fn entities_in(host: &dyn ClientHost, low: [f64; 3], high: [f64; 3]) -> Vec<EntityRef> {
    let meets = |e: &EntityRef| {
        e.bounding_box(host).is_some_and(|[min, max]| (0..3).all(|i| min[i] < high[i] && max[i] > low[i]))
    };
    entities(host).into_iter().filter(meets).collect()
}

/// The entity type's id (`minecraft:zombie`).
pub fn kind(host: &dyn ClientHost, e: EntityRef) -> String {
    e.kind(host).map(|k| k.id(host)).unwrap_or_default()
}

pub fn player_entity(host: &dyn ClientHost) -> Option<EntityRef> {
    // not the camera's entity: a spectator's camera follows someone else
    me(host)
}

/// The entity's position `partial` ticks past the last one.
pub fn lerped_position(host: &dyn ClientHost, e: EntityRef, partial: f32) -> Option<[f64; 3]> {
    let now = e.position(host)?;
    let old = e.previous_position(host).unwrap_or(now);
    Some([0, 1, 2].map(|i| old[i] + (now[i] - old[i]) * partial as f64))
}

pub fn render_distance(host: &dyn ClientHost) -> i32 {
    host.graphics_options().render_distance
}

/// `EntityUtils.isInRenderDistance`.
pub fn in_render_distance(host: &dyn ClientHost, camera: [f64; 3], pos: [f64; 3]) -> bool {
    let d = ((render_distance(host) + 1) * 16) as f64;
    (camera[0] - pos[0]).abs() < d && (camera[2] - pos[2]).abs() < d
}

pub fn squared_distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]) * (a[i] - b[i])).sum()
}

/// `PlayerUtils.distanceToCamera(entity)`: to its eyes.
pub fn distance_to_camera(host: &dyn ClientHost, camera: [f64; 3], e: EntityRef) -> f64 {
    e.eye_position(host).map_or(0.0, |p| squared_distance(camera, p).sqrt())
}

/// `EntityUtils.getColorFromDistance`.
pub fn color_from_distance(distance: f64) -> Color {
    let percent = distance / 60.0;
    if !(0.0..=1.0).contains(&percent) {
        return rgba(0, 255, 0, 255);
    }
    if percent < 0.5 {
        rgba(255, (255.0 * percent / 0.5) as i32, 0, 255)
    } else {
        rgba(255 - (255.0 * (percent - 0.5) / 0.5) as i32, 255, 0, 255)
    }
}

/// `EntityUtils.getColorFromHealth`.
pub fn color_from_health(host: &dyn ClientHost, e: EntityRef, non_living: Color) -> Color {
    if !crate::mobs::is_living(host, e) {
        return non_living;
    }
    let (health, max) = (crate::mobs::health(host, e).unwrap_or(0.0), crate::mobs::max_health(host, e).unwrap_or(0.0));
    if max <= 0.0 {
        return non_living;
    }
    let percent = (health / max).clamp(0.0, 1.0) as f64;
    if percent < 0.5 {
        rgba(255, (255.0 * (percent / 0.5)) as i32, 0, 255)
    } else {
        rgba(255 - (255.0 * ((percent - 0.5) / 0.5)) as i32, 255, 0, 255)
    }
}

/// `equalsIgnoreCase`
pub fn same_name(a: &str, b: &str) -> bool {
    a == b || a.to_lowercase() == b.to_lowercase()
}

pub fn is_friend(host: &dyn ClientHost, e: EntityRef) -> bool {
    e.name(host).is_some_and(|n| crate::systems::friends::is_friend(&n))
}

/// `PlayerUtils.getPlayerColor`. Team colours are not read: the client API has none.
pub fn player_color(host: &dyn ClientHost, e: EntityRef, default: Color) -> Color {
    if is_friend(host, e) {
        return crate::renderer::with_alpha(crate::systems::config::get().friend_color.get(), default.a);
    }
    default
}

/// The colour of an entity by its spawn category, players aside (ESP and Tracers).
pub fn category(host: &dyn ClientHost, e: EntityRef) -> Option<MobCategory> {
    e.kind(host).and_then(|k| k.category(host))
}

fn mul(m: &[f32; 16], v: [f64; 4]) -> [f64; 4] {
    std::array::from_fn(|r| (0..4).map(|c| m[c * 4 + r] as f64 * v[c]).sum())
}

/// `NametagUtils.to2D` without its scale: window pixels from the top left, and the clip `w`
/// (negative behind the camera, where the point is mirrored as Meteor does for offscreen arrows).
pub fn to_screen(camera: &Camera, window: [f64; 2], pos: [f64; 3]) -> [f64; 3] {
    let p = camera.position;
    let view = mul(&camera.view, [pos[0] - p[0], pos[1] - p[1], pos[2] - p[2], 1.0]);
    let clip = mul(&camera.projection, view);
    let w = if clip[3] == 0.0 { 1e-9 } else { clip[3] };
    let half = 0.5 / w;
    let mut x = (clip[0] * half + 0.5) * window[0];
    let mut y = (clip[1] * half + 0.5) * window[1];
    if clip[3] <= 0.0 {
        (x, y) = (window[0] - x, window[1] - y);
    }
    [x, window[1] - y, clip[3]]
}

thread_local!(static HUD_HIDDEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

pub fn note_hud_hidden(hidden: bool) {
    HUD_HIDDEN.set(hidden);
}

/// `guiRenderState.isHudHidden` (F1), as the last frame's GUI reported it.
pub fn hud_hidden() -> bool {
    HUD_HIDDEN.get()
}

pub fn window(host: &dyn ClientHost) -> [f64; 2] {
    host.window_size().map_or([1.0, 1.0], |[w, h]| [w as f64, h as f64])
}

/// Solves `m * x = v` for a column-major 4x4.
fn solve(m: &[f32; 16], v: [f64; 4]) -> Option<[f64; 4]> {
    let mut a: [[f64; 5]; 4] = std::array::from_fn(|r| {
        std::array::from_fn(|c| if c < 4 { m[c * 4 + r] as f64 } else { v[r] })
    });
    for col in 0..4 {
        let pivot = (col..4).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs() < 1e-12 {
            return None;
        }
        a.swap(col, pivot);
        for r in 0..4 {
            if r != col {
                let f = a[r][col] / a[col][col];
                for c in col..5 {
                    a[r][c] -= f * a[col][c];
                }
            }
        }
    }
    Some(std::array::from_fn(|i| a[i][4] / a[i][i]))
}

/// `RenderUtils.center`: a point of the world in the middle of the screen, where tracers start.
pub fn screen_center(host: &dyn ClientHost, view: &WorldRenderView) -> [f64; 3] {
    let at = host.camera().and_then(|c| {
        let eye = solve(&c.projection, [0.0, 0.0, 0.5, 1.0])?;
        let rel = solve(&c.view, eye.map(|x| x / eye[3]))?;
        Some([0, 1, 2].map(|i| c.position[i] + rel[i] / rel[3]))
    });
    at.unwrap_or(view.camera)
}

thread_local! {
    static HELD: std::cell::RefCell<std::collections::HashSet<String>> = Default::default();
    static FULLBRIGHT: std::cell::Cell<(u8, bool)> = const { std::cell::Cell::new((0, false)) };
}

/// Fed by every key and mouse button event.
pub fn key_event(name: &str, pressed: bool) {
    HELD.with_borrow_mut(|h| if pressed { h.insert(name.to_owned()) } else { h.remove(name) });
}

/// `Input.isKeyPressed`, by vanilla key name.
pub fn key_down(name: &str) -> bool {
    crate::gui::can_use_keys() && HELD.with_borrow(|h| h.contains(name))
}

/// The white lightmap, shared by the modules that ask for it (one bit each).
pub fn want_fullbright(host: &mut dyn ClientHost, bit: u8, on: bool) {
    let (bits, before) = FULLBRIGHT.get();
    let new = if on { bits | bit } else { bits & !bit };
    if bits == 0 && new != 0 {
        let before = host.fullbright();
        FULLBRIGHT.set((new, before));
        host.set_fullbright(true);
    } else {
        FULLBRIGHT.set((new, before));
        if bits != 0 && new == 0 {
            host.set_fullbright(before);
        }
    }
}

/// `BlockIterator`: the blocks within `h` across and `v` up and down of the player, chunk by
/// chunk and section by section as Java walks them.
pub fn block_iterator(host: &dyn ClientHost, h: i32, v: i32, mut visit: impl FnMut([i32; 3], mod_api::BlockState)) {
    let Some(level) = host.client_session().client_level() else { return };
    let Some(p) = me(host).and_then(|e| e.position(host)) else { return };
    let [ox, oy, oz] = p.map(|c| c.floor() as i32);
    let (x1, x2, y1, y2, z1, z2) = (ox - h, ox + h, oy - v, oy + v, oz - h, oz + h);
    for cx in (x1 >> 4)..=(x2 >> 4) {
        for cz in (z1 >> 4)..=(z2 >> 4) {
            for sy in (y1 >> 4)..=(y2 >> 4) {
                for y in y1.max(sy << 4)..=y2.min((sy << 4) + 15) {
                    for z in z1.max(cz << 4)..=z2.min((cz << 4) + 15) {
                        for x in x1.max(cx << 4)..=x2.min((cx << 4) + 15) {
                            if let Some(state) = level.block_state(host, [x, y, z]) {
                                visit([x, y, z], state);
                            }
                        }
                    }
                }
            }
        }
    }
}

crate::meteor_enum!(
    pub enum SortPriority {
        LowestDistance => "LowestDistance", HighestDistance => "HighestDistance", LowestHealth => "LowestHealth",
        HighestHealth => "HighestHealth", ClosestAngle => "ClosestAngle"
    }
);

/// `PlayerUtils.squaredDistanceTo(entity)`.
pub fn squared_distance_to(host: &dyn ClientHost, e: EntityRef) -> f64 {
    let me = player_entity(host).and_then(|p| p.position(host));
    match (me, e.position(host)) {
        (Some(me), Some(at)) => squared_distance(me, at),
        _ => f64::MAX,
    }
}

pub fn is_within(host: &dyn ClientHost, e: EntityRef, range: f64) -> bool {
    squared_distance_to(host, e) <= range * range
}

/// `TargetUtils.get`: the first of the good entities by `priority`.
pub fn target(host: &dyn ClientHost, good: &dyn Fn(EntityRef) -> bool, priority: SortPriority) -> Option<EntityRef> {
    let me = player_entity(host)?;
    let mut list: Vec<EntityRef> = entities(host).into_iter().filter(|e| *e != me && good(*e)).collect();
    sort_by_priority(host, &mut list, priority);
    list.first().copied()
}

/// `SortPriority.compare`.
pub fn sort_by_priority(host: &dyn ClientHost, list: &mut [EntityRef], priority: SortPriority) {
    let health = |e: EntityRef| crate::mobs::health(host, e);
    let by_health = |a: EntityRef, b: EntityRef| match (health(a), health(b)) {
        (None, None) => std::cmp::Ordering::Equal,
        (Some(_), None) => std::cmp::Ordering::Greater,
        (None, Some(_)) => std::cmp::Ordering::Less,
        (Some(a), Some(b)) => a.total_cmp(&b),
    };
    let angle = |e: EntityRef| {
        let look = host.local_rotation().unwrap_or_default();
        let (yaw, pitch) = crate::interact::angles_to_entity(host, e).unwrap_or_default();
        let (dy, dx) = ((yaw - f64::from(look[0])).abs(), (pitch - f64::from(look[1])).abs());
        dy * dy + dx * dx
    };
    list.sort_by(|&a, &b| match priority {
        SortPriority::LowestDistance => squared_distance_to(host, a).total_cmp(&squared_distance_to(host, b)),
        SortPriority::HighestDistance => squared_distance_to(host, b).total_cmp(&squared_distance_to(host, a)),
        SortPriority::LowestHealth => by_health(a, b),
        SortPriority::HighestHealth => by_health(b, a),
        SortPriority::ClosestAngle => match (crate::mobs::is_living(host, a), crate::mobs::is_living(host, b)) {
            (false, false) => std::cmp::Ordering::Equal,
            (true, false) => std::cmp::Ordering::Greater,
            (false, true) => std::cmp::Ordering::Less,
            (true, true) => angle(a).total_cmp(&angle(b)),
        },
    });
}

pub fn is_baby(host: &dyn ClientHost, e: EntityRef) -> bool {
    crate::mobs::baby(host, e)
}

/// `Mob.isSaddled()`.
pub fn is_saddled(host: &dyn ClientHost, e: EntityRef) -> bool {
    crate::mobs::equipment(host, e, mod_api::EquipmentSlot::Saddle).is_some()
}

/// `Utils.getFileWorldName`: the save's folder, or the server's address.
pub fn file_world_name(host: &dyn ClientHost) -> String {
    let server = host.client_session().client_server();
    let name = server.and_then(|s| if s.integrated_local { s.save_folder } else { s.address }).unwrap_or_default();
    name.chars().map(|c| if c.is_whitespace() || "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect()
}

/// `Utils.getWorldName`.
pub fn world_name(host: &dyn ClientHost) -> String {
    let server = host.client_session().client_server();
    server.and_then(|s| if s.integrated_local { s.save_folder } else { s.address }).unwrap_or_default()
}

pub struct LocalTime {
    pub year: i32,
    pub month: i32,
    pub day: i32,
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
}

/// The wall clock in the computer's time zone.
pub fn local_time() -> LocalTime {
    #[repr(C)]
    struct Tm {
        sec: i32,
        min: i32,
        hour: i32,
        mday: i32,
        mon: i32,
        year: i32,
        rest: [i64; 8],
    }
    #[cfg(not(windows))]
    unsafe extern "C" {
        fn localtime_r(time: *const i64, result: *mut Tm) -> *mut Tm;
    }
    // Windows has the same call with the arguments the other way round; it fills the nine numbers at the start of `Tm`.
    #[cfg(windows)]
    unsafe extern "C" {
        fn _localtime64_s(out: *mut Tm, time: *const i64) -> i32;
    }
    #[cfg(windows)]
    unsafe fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm {
        // SAFETY: the caller passes valid pointers.
        if unsafe { _localtime64_s(out, time) } == 0 { out } else { std::ptr::null_mut() }
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let mut tm = Tm { sec: 0, min: 0, hour: 0, mday: 1, mon: 0, year: 70, rest: [0; 8] };
    // SAFETY: both pointers are to locals; `Tm` begins as C's `struct tm` does and is at least as large.
    unsafe { localtime_r(&now, &mut tm) };
    LocalTime { year: tm.year + 1900, month: tm.mon + 1, day: tm.mday, hour: tm.hour, minute: tm.min, second: tm.sec }
}

/// `Random.nextDouble`: 0 up to 1.
pub fn random() -> f64 {
    thread_local! {
        static SEED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }
    let mut s = SEED.get();
    if s == 0 {
        s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64 | 1);
    }
    s ^= s << 13;
    s ^= s >> 7;
    s ^= s << 17;
    SEED.set(s);
    (s >> 11) as f64 / (1u64 << 53) as f64
}

/// `String.format("%.<digits>f")`: Java rounds the shortest decimal form half up.
pub fn fixed(n: f64, digits: usize) -> String {
    let shortest = format!("{n}");
    let Some((whole, fraction)) = shortest.split_once('.') else { return format!("{n:.digits$}") };
    if !n.is_finite() || fraction.len() <= digits || fraction.as_bytes()[digits] != b'5' || fraction.len() > digits + 1 {
        return format!("{n:.digits$}");
    }
    // exactly half: away from zero, where Rust may go to the even digit
    let up = format!("{whole}.{}6", &fraction[..digits]);
    format!("{:.digits$}", up.parse::<f64>().unwrap_or(n))
}

/// `utils.world.Dimension`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dimension {
    Overworld,
    Nether,
    End,
}

impl Dimension {
    /// `PlayerUtils.getDimension`.
    pub fn now(host: &dyn ClientHost) -> Dimension {
        if host.client_session().client_level().is_none() {
            return Dimension::Overworld;
        }
        match host.dimension().rsplit(':').next() {
            Some("the_nether") => Dimension::Nether,
            Some("the_end") => Dimension::End,
            _ => Dimension::Overworld,
        }
    }
    pub fn opposite(self) -> Dimension {
        match self {
            Dimension::Overworld => Dimension::Nether,
            Dimension::Nether => Dimension::Overworld,
            Dimension::End => Dimension::End,
        }
    }
    /// The factor that takes a coordinate here to the opposite dimension.
    pub fn scale(self) -> f64 {
        match self {
            Dimension::Overworld => 1.0 / 8.0,
            Dimension::Nether => 8.0,
            Dimension::End => 1.0,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Dimension::Overworld => "Overworld",
            Dimension::Nether => "Nether",
            Dimension::End => "End",
        }
    }
}

/// `Utils.getPlayerSpeed`: blocks a second.
pub fn player_speed(host: &dyn ClientHost) -> [f64; 3] {
    let Some(e) = player_entity(host) else { return [0.0; 3] };
    let (Some(now), Some(old)) = (e.position(host), e.previous_position(host)) else { return [0.0; 3] };
    let by = crate::modules::world::timer::multiplier() * 20.0;
    [0, 1, 2].map(|i| (now[i] - old[i]) * by)
}

/// `Utils.getWorldTime`.
pub fn world_time(host: &dyn ClientHost) -> String {
    let Some(level) = host.client_session().client_level() else { return "00:00".to_owned() };
    // the Nether has no clock of its own
    let clock = if Dimension::now(host) == Dimension::Nether { 0 } else { level.day_time(host).unwrap_or(0) };
    let ticks = (clock + 6000).rem_euclid(24000);
    format!("{:02}:{:02}", ticks / 1000, ((ticks % 1000) as f64 / 1000.0 * 60.0) as i64)
}

/// `utils.misc.HorizontalDirection.get`: the name and the axes it goes along.
pub fn horizontal_direction(yaw: f32) -> (&'static str, &'static str) {
    const ALL: [(&str, &str); 8] = [
        ("South", "Z+"),
        ("South West", "X- Z+"),
        ("West", "X-"),
        ("North West", "X- Z-"),
        ("North", "Z-"),
        ("North East", "X+ Z-"),
        ("East", "X+"),
        ("South East", "X+ Z+"),
    ];
    let mut yaw = yaw % 360.0;
    if yaw < 0.0 {
        yaw += 360.0;
    }
    ALL[((yaw + 22.5) / 45.0) as usize % 8]
}

/// Milliseconds since the epoch.
pub fn millis() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// `utils.misc.Names`: translated names without colour codes.
pub mod names {
    use mod_api::ClientHost;

    pub fn translated(host: &dyn ClientHost, key: &str) -> String {
        let text = mod_api::prelude::ConfigClientHost::translate(host, key).unwrap_or_else(|| key.to_owned());
        strip_color(&text)
    }
    /// `StringUtil.stripColor`.
    pub fn strip_color(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\u{a7}' && chars.peek().is_some_and(|n| n.is_ascii_digit() || "abcdefklmnorABCDEFKLMNOR".contains(*n)) {
                chars.next();
            } else {
                out.push(c);
            }
        }
        out
    }
    fn key(kind: &str, id: &str) -> String {
        let (space, path) = id.split_once(':').unwrap_or(("minecraft", id));
        format!("{kind}.{space}.{}", path.replace('/', "."))
    }
    pub fn effect(host: &dyn ClientHost, id: &str) -> String {
        translated(host, &key("effect", id))
    }
    pub fn block(host: &dyn ClientHost, id: &str) -> String {
        translated(host, &key("block", id))
    }
    /// Block items carry their block's name.
    pub fn item(host: &dyn ClientHost, id: &str) -> String {
        let own = key("item", id);
        match mod_api::prelude::ConfigClientHost::translate(host, &own) {
            Some(text) if text != own => strip_color(&text),
            _ => {
                let block = key("block", id);
                match mod_api::prelude::ConfigClientHost::translate(host, &block) {
                    Some(text) if text != block => strip_color(&text),
                    _ => own,
                }
            }
        }
    }
    pub fn enchantment(host: &dyn ClientHost, id: &str) -> String {
        translated(host, &key("enchantment", id))
    }
    pub fn entity_type(host: &dyn ClientHost, id: &str) -> String {
        translated(host, &key("entity", id))
    }
    pub fn particle(id: &str) -> String {
        let path = id.split_once(':').map_or(id, |(_, p)| p);
        crate::settings::capitalize(&path.replace('_', " "))
    }
}

pub fn is_player(host: &dyn ClientHost, e: EntityRef) -> bool {
    kind(host, e) == "minecraft:player"
}

/// `mc.player`, whatever the camera follows.
pub fn me(host: &dyn ClientHost) -> Option<EntityRef> {
    host.local_player().map(|p| p.entity())
}

/// `EntityUtils.getGameMode(player)`, from the tab list.
pub fn game_mode(host: &dyn ClientHost, e: EntityRef) -> Option<mod_api::GameMode> {
    // a fake player's own UUID is in no player list, whatever its name
    if crate::fakes::get(e.id()).is_some() {
        return None;
    }
    let name = e.name(host)?;
    let list = host.client_session().client_tab_list()?;
    list.entries.iter().find(|p| p.name == name).map(|p| p.game_mode)
}

/// `EntityUtils.getName`: a player's name, or the type's.
pub fn entity_name(host: &dyn ClientHost, e: EntityRef) -> String {
    let kind = kind(host, e);
    if kind == "minecraft:player" {
        return e.name(host).unwrap_or_default();
    }
    let key = format!("entity.{}", kind.replacen(':', ".", 1));
    host.translate(&key).unwrap_or(key)
}

/// `Utils.random(min, max)`, `max` excluded.
pub fn random_int(min: i32, max: i32) -> i32 {
    min + (random() * f64::from(max - min)) as i32
}

/// The block at `pos` of the client's level.
pub fn block_id(host: &dyn ClientHost, pos: [i32; 3]) -> Option<String> {
    host.client_session().client_level()?.block(host, pos).map(|b| b.id(host).to_string())
}

/// `EntityUtils.isAttackable`: the filter of `EntityTypeListSetting.onlyAttackable()`.
pub fn is_attackable(id: &str) -> bool {
    !matches!(
        id.strip_prefix("minecraft:").unwrap_or(id),
        "area_effect_cloud" | "arrow" | "falling_block" | "firework_rocket" | "item" | "llama_spit" | "spectral_arrow"
            | "ender_pearl" | "experience_bottle" | "splash_potion" | "lingering_potion" | "trident"
            | "lightning_bolt" | "fishing_bobber" | "experience_orb" | "egg"
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn fixed_rounds_as_java() {
        for (v, places, text) in
            [(3.15, 1, "3.2"), (0.05, 1, "0.1"), (3.5, 1, "3.5"), (99.96, 1, "100.0"), (-1.25, 1, "-1.3"), (2.0, 2, "2.00"), (9.5, 0, "10")]
        {
            assert_eq!(super::fixed(v, places), text);
        }
    }
}
