//! What commands and misc modules need of the game that the mod API does not give, reached through
//! `native/misc.rs` (compiled inside the game's `game::remote` module). The table is good inside a
//! client tick's hook and while a chat message is being sent; outside, calls do nothing.
use crate::commands::{Node, Parsed};
use mod_api::{ClientHost, Compound, MobCategory, Tag, Text};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

pub struct Ops {
    /// The game's dispatcher for our tree.
    pub build: fn(*mut (), Vec<Node>) -> Rc<dyn Any>,
    pub parse: fn(*mut (), &dyn Any, &str) -> Parsed,
    /// `getSmartUsage` of a command's node.
    pub usage: fn(*mut (), &dyn Any, &str) -> Vec<String>,
    /// `ChatComponent.addRecentChat`
    pub add_recent: fn(*mut (), &str),
    /// `PacketUtils.getPackets()`
    pub packet_names: fn() -> Vec<String>,
    pub registry_ids: fn(*mut (), &str) -> Vec<String>,
    pub entity_categories: fn(*mut ()) -> Vec<(String, MobCategory)>,
    /// `ServerboundMovePlayerPacket.Pos`, or `StatusOnly` without a position; on ground and `horizontalCollision`.
    pub move_packet: fn(*mut (), Option<[f64; 3]>, bool, bool),
    /// `player.setPos`
    pub set_position: fn(*mut (), [f64; 3]),
    /// Where the vehicle is; None: no passenger.
    pub vehicle: fn(*mut ()) -> Option<[f64; 3]>,
    pub set_vehicle_position: fn(*mut (), [f64; 3]),
    /// `ServerboundMoveVehiclePacket.fromEntity(vehicle)`
    pub vehicle_packet: fn(*mut ()),
    /// `ServerboundPlayerInputPacket`
    pub input_packet: fn(*mut (), u8),
    /// `MultiPlayerGameMode.setLocalMode`
    pub set_mode: fn(*mut (), i32),
    /// `MultiPlayerGameMode.dropItem`
    pub drop_held: fn(*mut (), bool),
    /// `Abilities.invulnerable`, `Abilities.instabuild`
    pub abilities: fn(*mut ()) -> (bool, bool),
    /// `options.fov`, set past its range.
    pub set_fov: fn(*mut (), f32),
    /// `DownloadedPackSource.pushPack`
    pub send_brand: fn(*mut (), &str),
    pub push_pack: fn(*mut (), &crate::modules::misc::server_spoof::Pack),
    /// A signed `ServerboundChatPacket`, past every chat event.
    pub say: fn(*mut (), &str),
    /// `ServerboundCommandSuggestionPacket`
    pub ask_suggestions: fn(*mut (), i32, &str),
    pub server_state: fn(*mut ()) -> ServerState,
    /// Creates a stack of the item and its `[..]` components, puts it in the hotbar slot and sends it.
    pub give: fn(*mut (), &str, Option<String>, u32, Option<i32>) -> Result<(), String>,
    /// Changes the components of the held stack, here only.
    pub patch_held: fn(*mut (), Compound),
    pub patch_offhand: fn(*mut (), Compound),
    /// The plain text of the pages of the written book in a slot (40: off hand).
    pub book_pages: fn(*mut (), i32) -> Vec<String>,
    /// `ServerboundEditBookPacket`: slot, pages, title.
    pub edit_book: fn(*mut (), i32, Vec<String>, Option<String>),
    /// `Font.splitIgnoringLanguage`
    pub split_text: fn(*mut (), &str, i32) -> Vec<String>,
    /// Gives the held stack this component patch and count, and sends it.
    pub set_held: fn(*mut (), Compound, i32),
    /// The note block instrument of the block at a place (`state.instrument()`), by ordinal.
    pub instrument: fn(*mut (), [i32; 3]) -> u8,
    /// `ItemStack.validateStrict` of the held stack with this patch: the error.
    pub validate_held: fn(*mut (), &Compound) -> Option<String>,
    /// The held stack's NBT: pretty, and as text.
    pub held_nbt: fn(*mut ()) -> Option<(Text, String)>,
    /// The item of an item frame, as NBT.
    pub frame_item: fn(*mut (), u32) -> Option<Compound>,
    /// The inventory screen of another player, with its hands and armour (head first); again to
    /// show what they are now.
    pub view_inventory: fn(*mut (), Vec<Option<Compound>>),
    pub viewing_inventory: fn(*mut ()) -> bool,
    /// `Component.getString()` of a component's NBT.
    pub plain: fn(*mut (), &Tag) -> String,
    /// `Tag.toString()`, and `TagParser` the other way.
    pub to_snbt: fn(&Tag) -> String,
    pub parse_snbt: fn(&str) -> Option<Tag>,
    pub nbt_path: fn(&str, &Tag) -> Result<Vec<Tag>, PathFault>,
    /// Every data component type.
    pub component_ids: fn() -> &'static [&'static str],
}

/// Why `NbtPath.of` refused a path: a translation key, its arguments and the byte it stopped at.
pub type PathFault = (&'static str, Vec<String>, usize);

/// What `.server` tells of `mc.getCurrentServer()` and the level.
#[derive(Default)]
pub struct ServerState {
    pub motd: Option<String>,
    pub version: String,
    pub protocol: i64,
    pub difficulty: u8,
    pub local_difficulty: f32,
    /// `getDefaultClockTime()`
    pub clock: i64,
}

/// A server list ping's version and motd.
#[derive(Clone)]
pub struct Pinged {
    pub version: String,
    pub motd: String,
}
thread_local! {
    static PINGS: RefCell<HashMap<String, Pinged>> = RefCell::default();
}

/// Called for each pinged row while the server list shows.
pub fn note_ping(address: &str, ping: Pinged) {
    PINGS.with_borrow_mut(|p| p.insert(address.to_owned(), ping));
}
pub fn pinged(address: &str) -> Option<Pinged> {
    PINGS.with_borrow(|p| p.get(address).cloned())
}

thread_local! {
    static ARMED: Cell<Option<(*mut (), &'static Ops)>> = const { Cell::new(None) };
    static OPS: Cell<Option<&'static Ops>> = const { Cell::new(None) };
    static REGISTRIES: RefCell<HashMap<String, Rc<[String]>>> = RefCell::default();
    static CATEGORIES: RefCell<Rc<[(String, MobCategory)]>> = RefCell::new(Rc::from([]));
}

pub fn arm(game: *mut (), ops: &'static Ops) {
    ARMED.set(Some((game, ops)));
    OPS.set(Some(ops));
}

/// The dispatcher keeps the registries of its making: it is made in the first tick with a player, when
/// the server has told them. A frame or a key on the title screen would come too early.
pub fn build_commands(host: &dyn ClientHost) {
    if host.local_player().is_some() {
        call(|game, ops| crate::commands::build_tree(|nodes| (ops.build)(game, nodes)));
    }
}

pub fn disarm() {
    ARMED.set(None);
}

thread_local! {
    static DIFFICULTY: Cell<u8> = const { Cell::new(2) };
}
/// The game's difficulty, told every tick: the interface's `difficulty` only answers on a server.
pub fn note_difficulty(id: u8) {
    DIFFICULTY.set(id);
}
/// `mc.level.getDifficulty()` by its id: peaceful, easy, normal or hard.
pub fn difficulty() -> &'static str {
    ["peaceful", "easy", "normal", "hard"][usize::from(DIFFICULTY.get().min(3))]
}

fn call<R>(f: impl FnOnce(*mut (), &'static Ops) -> R) -> Option<R> {
    ARMED.get().map(|(game, ops)| f(game, ops))
}

/// A world was left: its data-driven registries go with it.
pub fn forget_registries() {
    REGISTRIES.with_borrow_mut(HashMap::clear);
}

/// `registry.keySet()`; empty while the game cannot say.
pub fn registry_ids(registry: &str) -> Rc<[String]> {
    if let Some(ids) = REGISTRIES.with_borrow(|r| r.get(registry).cloned()) {
        return ids;
    }
    let ids: Rc<[String]> = call(|g, o| (o.registry_ids)(g, registry)).unwrap_or_default().into();
    if !ids.is_empty() {
        REGISTRIES.with_borrow_mut(|r| r.insert(registry.to_owned(), ids.clone()));
    }
    ids
}

/// Every entity type with its `MobCategory`.
pub fn entity_categories() -> Rc<[(String, MobCategory)]> {
    if CATEGORIES.with_borrow(|c| c.is_empty()) {
        if let Some(all) = call(|g, o| (o.entity_categories)(g)) {
            CATEGORIES.set(all.into());
        }
    }
    CATEGORIES.with_borrow(Clone::clone)
}

/// Every packet as `clientbound/minecraft:x` or `serverbound/minecraft:x`.
pub fn packet_names() -> Vec<String> {
    OPS.get().map(|o| (o.packet_names)()).unwrap_or_default()
}

/// `PacketUtils.getPacket(name)`: with its direction, or the clientbound one before the serverbound.
pub fn packet(name: &str) -> Option<String> {
    let all = packet_names();
    if all.is_empty() {
        return Some(name.to_owned());
    }
    let id = |s: &str| if s.contains(':') { s.to_owned() } else { format!("minecraft:{s}") };
    let wanted = match name.split_once('/') {
        Some((way @ ("clientbound" | "serverbound"), rest)) => vec![format!("{way}/{}", id(rest))],
        _ => vec![format!("clientbound/{}", id(name)), format!("serverbound/{}", id(name))],
    };
    let legacy = || crate::legacy_packets::LEGACY.iter().find(|(old, _)| *old == name).map(|(_, now)| (*now).to_owned());
    wanted.into_iter().find(|w| all.contains(w)).or_else(legacy)
}

pub fn parse_command(tree: &dyn Any, text: &str) -> Option<Parsed> {
    call(|g, o| (o.parse)(g, tree, text))
}
pub fn command_usage(tree: &dyn Any, name: &str) -> Vec<String> {
    call(|g, o| (o.usage)(g, tree, name)).unwrap_or_default()
}
pub fn add_recent(text: &str) {
    call(|g, o| (o.add_recent)(g, text));
}
fn collides(host: &dyn ClientHost) -> bool {
    crate::utils::player_entity(host).and_then(|p| p.horizontal_collision(host)).unwrap_or(false)
}
pub fn send_position(host: &dyn ClientHost, at: [f64; 3], on_ground: bool) {
    call(|g, o| (o.move_packet)(g, Some(at), on_ground, collides(host)));
}
pub fn send_status(host: &dyn ClientHost, on_ground: bool) {
    call(|g, o| (o.move_packet)(g, None, on_ground, collides(host)));
}
pub fn set_position(at: [f64; 3]) {
    call(|g, o| (o.set_position)(g, at));
}
pub fn vehicle() -> Option<[f64; 3]> {
    call(|g, o| (o.vehicle)(g)).flatten()
}
pub fn set_vehicle_position(at: [f64; 3]) {
    call(|g, o| (o.set_vehicle_position)(g, at));
}
pub fn send_vehicle() {
    call(|g, o| (o.vehicle_packet)(g));
}
pub fn send_input(flags: u8) {
    call(|g, o| (o.input_packet)(g, flags));
}
pub fn set_mode(id: i32) {
    call(|g, o| (o.set_mode)(g, id));
}
pub fn drop_held(all: bool) {
    call(|g, o| (o.drop_held)(g, all));
}
pub fn invulnerable() -> bool {
    call(|g, o| (o.abilities)(g)).is_some_and(|a| a.0)
}
pub fn instabuild() -> bool {
    call(|g, o| (o.abilities)(g)).is_some_and(|a| a.1)
}
pub fn set_fov(fov: f32) {
    call(|g, o| (o.set_fov)(g, fov));
}
/// `BrandPayload`
pub fn send_brand(brand: &str) {
    call(|g, o| (o.send_brand)(g, brand));
}
pub fn push_pack(pack: &crate::modules::misc::server_spoof::Pack) {
    call(|g, o| (o.push_pack)(g, pack));
}
pub fn say(message: &str) {
    call(|g, o| (o.say)(g, message));
}
pub fn ask_suggestions(id: i32, command: &str) {
    call(|g, o| (o.ask_suggestions)(g, id, command));
}
pub fn server_state() -> Option<ServerState> {
    call(|g, o| (o.server_state)(g))
}
/// None: no game at hand.
pub fn give(id: &str, components: Option<String>, count: u32, slot: Option<i32>) -> Option<Result<(), String>> {
    call(|g, o| (o.give)(g, id, components, count, slot))
}
pub fn patch_held(patch: Compound) {
    call(|g, o| (o.patch_held)(g, patch));
}
pub fn patch_hand(patch: Compound, offhand: bool) {
    call(|g, o| if offhand { (o.patch_offhand)(g, patch) } else { (o.patch_held)(g, patch) });
}
/// `ServerboundEditBookPacket` with the pages the book in that slot shows.
pub fn sign_book(slot: i32, title: String) {
    call(|g, o| (o.edit_book)(g, slot, (o.book_pages)(g, slot), Some(title)));
}
pub fn edit_book(slot: i32, pages: Vec<String>, title: Option<String>) {
    call(|g, o| (o.edit_book)(g, slot, pages, title));
}
pub fn split_text(text: &str, width: i32) -> Vec<String> {
    call(|g, o| (o.split_text)(g, text, width)).unwrap_or_default()
}
pub fn set_held(patch: Compound, count: i32) {
    call(|g, o| (o.set_held)(g, patch, count));
}
pub fn instrument(pos: [i32; 3]) -> u8 {
    call(|g, o| (o.instrument)(g, pos)).unwrap_or(0)
}
pub fn validate_held(patch: &Compound) -> Option<String> {
    call(|g, o| (o.validate_held)(g, patch)).flatten()
}
pub fn held_nbt() -> Option<(Text, String)> {
    call(|g, o| (o.held_nbt)(g)).flatten()
}
pub fn frame_item(id: u32) -> Option<Compound> {
    call(|g, o| (o.frame_item)(g, id)).flatten()
}
pub fn plain(text: &Tag) -> Option<String> {
    call(|g, o| (o.plain)(g, text))
}
/// `Tag.toString()`.
pub fn to_snbt(tag: &Tag) -> String {
    call(|_, o| (o.to_snbt)(tag)).unwrap_or_default()
}
/// `TagParser.parseTag`; None when there is more after the tag.
pub fn parse_snbt(text: &str) -> Option<Tag> {
    call(|_, o| (o.parse_snbt)(text)).flatten()
}
/// `NbtPath.of(path).get(tag)`; nothing found is an empty list.
pub fn nbt_path(path: &str, tag: &Tag) -> Result<Vec<Tag>, PathFault> {
    call(|_, o| (o.nbt_path)(path, tag)).unwrap_or_else(|| Ok(Vec::new()))
}
pub fn component_ids() -> &'static [&'static str] {
    call(|_, o| (o.component_ids)()).unwrap_or_default()
}
pub fn view_inventory(items: Vec<Option<Compound>>) {
    call(|g, o| (o.view_inventory)(g, items));
}
pub fn viewing_inventory() -> bool {
    call(|g, o| (o.viewing_inventory)(g)).unwrap_or(false)
}

/// What a packet from the server says, as far as the modules here ask.
pub enum Received<'a> {
    Removed(&'a [u32]),
    Content,
    PlayersUpdated(Option<&'a [String]>),
    PlayersRemoved(&'a [u128]),
}

/// `PacketEvent.Receive`, before the game applies the packet.
pub fn received(host: &mut dyn ClientHost, packet: Received<'_>) {
    use crate::modules::each_active;
    match packet {
        Received::Removed(ids) => {
            for &id in ids {
                crate::commands::items::entity_removed(id);
            }
        }
        Received::Content => crate::modules::misc::inventory_tweaks::inventory(),
        Received::PlayersUpdated(added) => each_active(|m, b| b.players_updated(m, &mut *host, added)),
        Received::PlayersRemoved(ids) => each_active(|m, b| b.players_removed(m, &mut *host, ids)),
    }
}

thread_local! {
    static PACKET_MODULES: std::cell::RefCell<Vec<&'static str>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Lets a module of another mod hear `packet_arrives` and `packet_leaves`: packets are only looked at for the modules
/// that asked for them.
pub fn watch_packets(module: &'static str) {
    PACKET_MODULES.with_borrow_mut(|all| all.push(module));
}

/// Whether a module looks at every packet: packet-canceller, packet-logger, anti-packet-kick's log, or one that asked
/// for them.
pub fn watches_packets() -> bool {
    let on = |n: &&str| crate::modules::get(n).is_some_and(|m| m.subscribed.get());
    crate::modules::misc::anti_packet_kick::logs()
        || ["packet-canceller", "packet-logger"].iter().any(|n| on(n))
        || PACKET_MODULES.with_borrow(|all| all.iter().any(|n| on(n)))
}

/// `PacketEvent.Receive` as a packet comes in; true: cancelled, and no later module hears of it.
pub fn packet_arrives(name: &str, data: &dyn Fn() -> String) -> bool {
    let mut cancelled = false;
    crate::modules::each_active(|m, b| cancelled = cancelled || b.packet_arrives(m, name, data));
    cancelled
}

/// `PacketEvent.Send`
pub fn packet_leaves(name: &str, data: &dyn Fn() -> String) -> bool {
    let mut cancelled = false;
    crate::modules::each_active(|m, b| cancelled = cancelled || b.packet_leaves(m, name, data));
    cancelled
}
