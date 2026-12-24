//! `systems.modules.world.HighwayBuilder`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::modules::render::better_tooltips::{contents, echest_items, echest_tick};
use crate::renderer::{self, Color, Renderer3D, ShapeMode, dir};
use crate::settings::{ListOf, Setting, Settings, boolean, color, double, int, list};
use crate::{gui::nametag, gui::render::Renderer, interact, inv, place, utils};
use mod_api::{ClientHost, DrawContext, HostBlockStates, ItemStack, MovementInputEvent};
use std::collections::{HashSet, VecDeque};

type Pos = [i32; 3];

crate::meteor_enum!(
    pub enum Floor { Replace => "Replace", PlaceMissing => "PlaceMissing" }
);
crate::meteor_enum!(
    pub enum Rotation { None => "None", Mine => "Mine", Place => "Place", Both => "Both" }
);
crate::meteor_enum!(
    pub enum BlockadeType { Full => "Full", Partial => "Partial", Shulker => "Shulker" }
);

impl Rotation {
    fn mine(self) -> bool {
        matches!(self, Rotation::Mine | Rotation::Both)
    }
    fn place(self) -> bool {
        matches!(self, Rotation::Place | Rotation::Both)
    }
}

impl BlockadeType {
    fn columns(self) -> i32 {
        match self {
            BlockadeType::Full => 6,
            BlockadeType::Partial => 4,
            BlockadeType::Shulker => 3,
        }
    }
}

/// `utils.misc.HorizontalDirection`, counted anticlockwise seen from above from south.
#[derive(Clone, Copy, PartialEq)]
struct Dir(i32);

impl Dir {
    const OFFSET: [[i32; 2]; 8] = [[0, 1], [1, 1], [1, 0], [1, -1], [0, -1], [-1, -1], [-1, 0], [-1, 1]];
    const YAW: [f32; 8] = [0.0, -45.0, -90.0, -135.0, 180.0, 135.0, 90.0, 45.0];
    fn get(yaw: f32) -> Dir {
        let yaw = yaw.rem_euclid(360.0);
        // South, south west, west, ... clockwise in yaw, which counts down here.
        Dir((8 - ((yaw + 22.5) / 45.0) as i32).rem_euclid(8))
    }
    fn yaw(self) -> f32 {
        Self::YAW[self.0 as usize]
    }
    fn diagonal(self) -> bool {
        self.0 % 2 == 1
    }
    fn opposite(self) -> Dir {
        Dir((self.0 + 4) % 8)
    }
    fn rotate_left(self) -> Dir {
        Dir((self.0 + 1) % 8)
    }
    fn rotate_right(self) -> Dir {
        Dir((self.0 + 7) % 8)
    }
    fn rotate_left_skip_one(self) -> Dir {
        Dir((self.0 + 2) % 8)
    }
}

fn off(p: Pos, d: Dir, n: i32) -> Pos {
    [p[0] + Dir::OFFSET[d.0 as usize][0] * n, p[1], p[2] + Dir::OFFSET[d.0 as usize][1] * n]
}

fn up(p: Pos, y: i32) -> Pos {
    [p[0], p[1] + y, p[2]]
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Center,
    Forward,
    ReLevel,
    FillLiquids,
    MineFront,
    MineFloor,
    MineRailings,
    MineAboveRailings,
    PlaceCornerBlock,
    PlaceRailings,
    PlaceFloor,
    ThrowOutTrash,
    PlaceEChestBlockade,
    MineEChestBlockade,
    MineEnderChests,
    Restock,
    PlaceShulkerBlockade,
    MineShulkerBlockade,
    DefuseCrystalTraps,
}

#[derive(Default)]
struct Input {
    forward: bool,
    backward: bool,
    left: bool,
    right: bool,
    jump: bool,
    sneak: bool,
}

/// `DoubleMineBlock`.
struct DoubleMine {
    pos: Pos,
    block: String,
    face: [i32; 3],
    packet: bool,
    normal_start: i64,
    packet_start: i64,
    /// `getBreakDelta` of the block as it was.
    delta: f32,
}

#[derive(Default)]
struct RestockTask {
    materials: bool,
    pickaxes: bool,
    food: bool,
}

impl RestockTask {
    fn inactive(&self) -> bool {
        !self.materials && !self.pickaxes && !self.food
    }
    fn item(&self) -> &'static str {
        if self.materials {
            "building materials"
        } else if self.pickaxes {
            "pickaxes"
        } else if self.food {
            "food"
        } else {
            "unknown"
        }
    }
}

struct HighwayBuilder {
    width: Setting<i32>,
    height: Setting<i32>,
    floor: Setting<Floor>,
    railings: Setting<bool>,
    corner_block: Setting<bool>,
    mine_above_railings: Setting<bool>,
    rotation: Setting<Rotation>,
    disconnect_on_toggle: Setting<bool>,
    pause_on_lag: Setting<bool>,
    destroy_crystal_traps: Setting<bool>,
    double_mine: Setting<bool>,
    fast_break: Setting<bool>,
    dont_break_tools: Setting<bool>,
    break_durability: Setting<i32>,
    save_pickaxes: Setting<i32>,
    break_delay: Setting<i32>,
    blocks_per_tick: Setting<i32>,
    blocks_to_place: Setting<Vec<String>>,
    place_range: Setting<f64>,
    place_delay: Setting<i32>,
    placements_per_tick: Setting<i32>,
    trash_items: Setting<Vec<String>>,
    inventory_delay: Setting<i32>,
    eject_useless_shulkers: Setting<bool>,
    search_ender_chest: Setting<bool>,
    search_shulkers: Setting<bool>,
    min_empty: Setting<i32>,
    mine_ender_chests: Setting<bool>,
    blockade_type: Setting<BlockadeType>,
    save_echests: Setting<i32>,
    rebreak_echests: Setting<bool>,
    rebreak_delay: Setting<i32>,
    render_mine: Setting<bool>,
    mine_shape: Setting<ShapeMode>,
    mine_side: Setting<Color>,
    mine_line: Setting<Color>,
    render_place: Setting<bool>,
    place_shape: Setting<ShapeMode>,
    place_side_color: Setting<Color>,
    place_line: Setting<Color>,

    dir: Option<Dir>,
    left: Dir,
    right: Dir,
    input: Input,
    state: State,
    last: State,
    start: [f64; 3],
    blocks_broken: i32,
    blocks_placed: i32,
    last_breaking: Pos,
    display_info: bool,
    warned: bool,
    suspended: bool,
    inventory: bool,
    /// Set once the module has errored, so the rest of this tick does nothing.
    stopped: bool,
    place_timer: i32,
    break_timer: i32,
    count: i32,
    tick_count: i64,
    ignore_crystals: HashSet<u32>,
    normal_mining: Option<DoubleMine>,
    packet_mining: Option<DoubleMine>,
    rate_limited: bool,
    task: RestockTask,
    // `ReLevel`
    relevel_timer: i32,
    // `ThrowOutTrash`
    skip_slot: i32,
    timer_enabled: bool,
    first_tick: bool,
    threw_items: bool,
    throw_timer: i32,
    // `MineEnderChests`
    minimum_obsidian: i32,
    first: bool,
    primed: bool,
    echest_stopping: bool,
    echest_stop_timer: i32,
    move_timer: i32,
    echest_rebreak_timer: i32,
    timeout: i32,
    // `Restock`
    minimum_slots: i32,
    restock_stop_timer: i32,
    delay_timer: i32,
    break_container: bool,
    indicate_stopping: bool,
    restock_slot: i32,
    // `MineShulkerBlockade`
    shulker_stopping: bool,
    shulker_stop_timer: i32,
    // `DefuseCrystalTraps`
    cooldown: i32,
    shots: i32,
    target: Option<u32>,
    drawn: i32,
}

pub fn register() {
    crate::modules::add(Info::new(Category::World, "highway-builder", "Automatically builds highways."), HighwayBuilder::new);
}

impl HighwayBuilder {
    fn new(settings: &Settings) -> Self {
        let general = settings.default_group();
        let width = general.add(int("width", "Width of the highway.", 4).min(1).max(5).slider(1, 5));
        let height = general.add(int("height", "Height of the highway.", 3).min(2).max(5).slider(2, 5));
        let floor = general.add(Floor::setting("floor", "What floor placement mode to use.", Floor::Replace));
        let railings = general.add(boolean("railings", "Builds railings next to the highway.", true));
        let r = railings.clone();
        let corner_block = general.add(
            boolean("corner-support-block", "Places a support block underneath the railings, to prevent air placing.", true)
                .visible(move || r.get()),
        );
        let mine_above_railings = general.add(boolean("mine-above-railings", "Mines blocks above railings.", true));
        let rotation = general.add(Rotation::setting("rotation", "Mode of rotation.", Rotation::Both));
        let disconnect_on_toggle = general.add(boolean(
            "disconnect-on-toggle",
            "Automatically disconnects when the module is turned off, for example for not having enough blocks.",
            false,
        ));
        let pause_on_lag = general.add(boolean("pause-on-lag", "Pauses the current process while the server stops responding.", true));
        let destroy_crystal_traps =
            general.add(boolean("destroy-crystal-traps", "Use a bow to defuse crystal traps safely from a distance. An infinity bow is recommended.", true));

        let digging = settings.group("Digging");
        let double_mine = digging.add(boolean("double-mine", "Whether to double mine blocks when applicable (normal mine and packet mine simultaneously).", true));
        let d = double_mine.clone();
        let fast_break = digging.add(
            boolean(
                "fast-break",
                "Whether to finish breaking blocks faster than normal while double mining.",
                true,
            )
            .visible(move || d.get()),
        );
        let dont_break_tools = digging.add(boolean("dont-break-tools", "Don't break tools.", false));
        let d = dont_break_tools.clone();
        let break_durability = digging.add(
            int("durability-percentage", "The durability percentage at which to stop using a tool.", 2)
                .min(1)
                .max(100)
                .slider(1, 100)
                .visible(move || d.get()),
        );
        let d = dont_break_tools.clone();
        let save_pickaxes = digging.add(
            int("save-pickaxes", "How many pickaxes to ensure are saved. Hitting this number in your inventory will trigger a restock or the module toggling off.", 1)
                .min(0)
                .max(36)
                .slider(0, 36)
                .visible(move || !d.get()),
        );
        let break_delay = digging.add(int("break-delay", "The delay between breaking blocks.", 0).min(0));
        let blocks_per_tick = digging.add(
            int("blocks-per-tick", "The maximum amount of blocks that can be mined in a tick. Only applies to blocks instantly breakable.", 1)
                .min(1)
                .max(100)
                .slider(1, 25),
        );

        let paving = settings.group("Paving");
        let blocks_to_place = paving.add(list(ListOf::Block, "blocks-to-place", "Blocks it is allowed to place.", &["minecraft:obsidian"]));
        let place_range = paving.add(double("place-range", "The maximum distance at which you can place blocks.", 4.5).slider_max(5.5));
        let place_delay = paving.add(int("place-delay", "The delay between placing blocks.", 0).min(0));
        let placements_per_tick = paving.add(int("placements-per-tick", "The maximum amount of blocks that can be placed in a tick.", 1).min(1));

        let inventory = settings.group("Inventory");
        let trash_items = inventory.add(list(
            ListOf::Item,
            "trash-items",
            "Items that are considered trash and can be thrown out.",
            &[
                "minecraft:netherrack", "minecraft:quartz", "minecraft:gold_nugget", "minecraft:golden_sword",
                "minecraft:glowstone_dust", "minecraft:glowstone", "minecraft:blackstone", "minecraft:basalt",
                "minecraft:ghast_tear", "minecraft:soul_sand", "minecraft:soul_soil", "minecraft:rotten_flesh",
                "minecraft:magma_block",
            ],
        ));
        let inventory_delay = inventory.add(int("inventory-delay", "Delay in ticks on inventory interactions.", 3).min(0));
        let eject_useless_shulkers = inventory.add(boolean(
            "eject-useless-shulkers",
            "Whether you should eject useless shulkers. Warning - will throw out any shulkers that don't contain blocks to place, pickaxes, or food. Be careful with your kits.",
            true,
        ));
        let search_ender_chest = inventory.add(boolean("search-ender-chest", "Searches your ender chest to find items to use. Be careful with this one, especially if you let it search through shulkers.", false));
        let search_shulkers = inventory.add(boolean("search-shulkers", "Searches through shulkers to find items to use.", true));
        let min_empty = inventory.add(int("minimum-empty-slots", "The minimum amount of empty slots you want left after mining obsidian.", 3).slider(0, 9).min(0));
        let mine_ender_chests = inventory.add(boolean("mine-ender-chests", "Mines ender chests for obsidian.", true));
        let m = mine_ender_chests.clone();
        let blockade_type = inventory.add(
            BlockadeType::setting("echest-blockade-type", "What blockade type to use (the structure placed when mining echests).", BlockadeType::Full)
                .visible(move || m.get()),
        );
        let m = mine_ender_chests.clone();
        let save_echests = inventory.add(
            int("save-ender-chests", "How many ender chests to ensure are saved. Hitting this number in your inventory will trigger a restock or the module toggling off.", 2)
                .min(0)
                .max(64)
                .slider(0, 64)
                .visible(move || m.get()),
        );
        let m = mine_ender_chests.clone();
        let rebreak_echests = inventory.add(
            boolean("instantly-rebreak-echests", "Whether or not to use the instant rebreak exploit to break echests.", false)
                .visible(move || m.get()),
        );
        let (m, b) = (mine_ender_chests.clone(), rebreak_echests.clone());
        let rebreak_delay = inventory.add(
            int("rebreak-delay", "Delay between rebreak attempts.", 0).slider_max(20).visible(move || m.get() && b.get()),
        );

        let rd = settings.group("Render Digging");
        let render_mine = rd.add(boolean("render-blocks-to-mine", "Render blocks to be mined.", true));
        let mine_shape = rd.add(ShapeMode::setting("blocks-to-mine-shape-mode", "How the blocks to be mined are rendered.", ShapeMode::Both));
        let mine_side = rd.add(color("blocks-to-mine-side-color", "Color of blocks to be mined.", Color::rgba(225, 25, 25, 25)));
        let mine_line = rd.add(color("blocks-to-mine-line-color", "Color of blocks to be mined.", Color::new(225, 25, 25)));
        let rp = settings.group("Render Paving");
        let render_place = rp.add(boolean("render-blocks-to-place", "Render blocks to be placed.", true));
        let place_shape = rp.add(ShapeMode::setting("blocks-to-place-shape-mode", "How the blocks to be placed are rendered.", ShapeMode::Both));
        let place_side_color = rp.add(color("blocks-to-place-side-color", "Color of blocks to be placed.", Color::rgba(25, 25, 225, 25)));
        let place_line = rp.add(color("blocks-to-place-line-color", "Color of blocks to be placed.", Color::new(25, 25, 225)));

        HighwayBuilder {
            width, height, floor, railings, corner_block, mine_above_railings, rotation, disconnect_on_toggle,
            pause_on_lag, destroy_crystal_traps, double_mine, fast_break, dont_break_tools, break_durability,
            save_pickaxes, break_delay, blocks_per_tick, blocks_to_place, place_range, place_delay,
            placements_per_tick, trash_items, inventory_delay, eject_useless_shulkers, search_ender_chest,
            search_shulkers, min_empty, mine_ender_chests, blockade_type, save_echests, rebreak_echests,
            rebreak_delay, render_mine, mine_shape, mine_side, mine_line, render_place, place_shape,
            place_side_color, place_line,
            dir: None, left: Dir(0), right: Dir(0), input: Input::default(), state: State::Forward,
            last: State::Forward, start: [0.0; 3], blocks_broken: 0, blocks_placed: 0, last_breaking: [0; 3],
            display_info: false, warned: false, suspended: true, inventory: true, stopped: false, place_timer: 0,
            break_timer: 0, count: 0, tick_count: 0, ignore_crystals: HashSet::new(), normal_mining: None,
            packet_mining: None, rate_limited: false, task: RestockTask::default(), relevel_timer: 30,
            skip_slot: -1, timer_enabled: false, first_tick: false, threw_items: false, throw_timer: 0,
            minimum_obsidian: 0, first: false, primed: false, echest_stopping: false, echest_stop_timer: 0,
            move_timer: 0, echest_rebreak_timer: 0, timeout: 0, minimum_slots: 0, restock_stop_timer: 0,
            delay_timer: 0, break_container: false, indicate_stopping: false, restock_slot: -1,
            shulker_stopping: false, shulker_stop_timer: 0, cooldown: 0, shots: 0, target: None, drawn: 0,
        }
    }
}

// ---- the world, the inventory

fn id_of(host: &dyn ClientHost, stack: &Option<ItemStack>) -> String {
    stack.as_ref().filter(|s| s.count() > 0).and_then(|s| inv::id_of(host, s.item())).unwrap_or_default()
}

fn block_id(host: &dyn ClientHost, pos: Pos) -> String {
    host.client_session()
        .client_level()
        .and_then(|l| l.block(host, pos))
        .map_or_else(|| "minecraft:air".to_owned(), |b| b.id(host).to_string())
}

fn is_air(id: &str) -> bool {
    matches!(id, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
}

fn has_fluid(host: &dyn ClientHost, pos: Pos) -> bool {
    host.client_session()
        .client_level()
        .and_then(|l| l.block_state(host, pos))
        .and_then(|s| host.state_fluid_state(s))
        .is_some_and(|f| f.amount > 0)
}

fn replaceable(host: &dyn ClientHost, pos: Pos) -> bool {
    host.client_session()
        .client_level()
        .and_then(|l| l.block_state(host, pos))
        .and_then(|s| host.block_states().replaceable(s))
        .unwrap_or(false)
}

fn full_block(host: &dyn ClientHost, block: &str) -> bool {
    // A block item's default state: the ones with a whole-cube collision box.
    let partial = ["_slab", "_stairs", "_fence", "_wall", "_pane", "_door", "_carpet", "_button", "_sign", "torch", "_bars", "chest", "_bed", "_head", "_skull", "_sapling", "flower", "_rail", "_plate", "anvil", "lantern", "chain", "candle"];
    let _ = host;
    !partial.iter().any(|p| block.contains(p))
}

fn is_falling(block: &str) -> bool {
    let b = block.strip_prefix("minecraft:").unwrap_or(block);
    matches!(b, "sand" | "red_sand" | "gravel" | "suspicious_sand" | "suspicious_gravel" | "dragon_egg")
        || b.ends_with("_concrete_powder")
        || b.ends_with("anvil")
}

fn is_shulker(id: &str) -> bool {
    id.ends_with("shulker_box")
}

fn is_pickaxe(id: &str) -> bool {
    id.ends_with("_pickaxe")
}

fn is_tool(id: &str) -> bool {
    ["_axe", "_hoe", "_pickaxe", "_shovel"].iter().any(|s| id.ends_with(s)) || id == "minecraft:shears"
}

/// `Utils.isFood` for an item `AutoEat` would eat (its default blacklist: that module's own
/// setting is read once it is ported).
fn is_edible(host: &dyn ClientHost, stack: &ItemStack) -> bool {
    const BLACKLIST: [&str; 9] = [
        "minecraft:enchanted_golden_apple", "minecraft:golden_apple", "minecraft:chorus_fruit",
        "minecraft:poisonous_potato", "minecraft:pufferfish", "minecraft:chicken", "minecraft:rotten_flesh",
        "minecraft:spider_eye", "minecraft:suspicious_stew",
    ];
    crate::modules::render::no_render::is_food(stack.item())
        && !BLACKLIST.contains(&inv::id_of(host, stack.item()).unwrap_or_default().as_str())
}

fn number(host: &dyn ClientHost, stack: &ItemStack, component: &str) -> i64 {
    match crate::modules::render::better_tooltips::component(host, stack, component) {
        Some(mod_api::Tag::Int(v)) => i64::from(v),
        Some(mod_api::Tag::Short(v)) => i64::from(v),
        Some(mod_api::Tag::Byte(v)) => i64::from(v),
        Some(mod_api::Tag::Long(v)) => v,
        _ => 0,
    }
}

fn enchantment_level(host: &dyn ClientHost, stack: &ItemStack, id: &str) -> i64 {
    fn find(tag: &mod_api::Tag, id: &str) -> i64 {
        let mod_api::Tag::Compound(c) = tag else { return 0 };
        for (k, v) in c.iter() {
            if k.to_string_lossy() == id {
                return match v {
                    mod_api::Tag::Int(v) => i64::from(*v),
                    mod_api::Tag::Short(v) => i64::from(*v),
                    mod_api::Tag::Byte(v) => i64::from(*v),
                    _ => 0,
                };
            }
            let inner = find(v, id);
            if inner != 0 {
                return inner;
            }
        }
        0
    }
    crate::modules::render::better_tooltips::component(host, stack, "minecraft:enchantments").map_or(0, |t| find(&t, id))
}

/// `FindItemResult.slot` and `count` over the main inventory `from..=to`.
fn find(host: &dyn ClientHost, from: i32, to: i32, good: &dyn Fn(&ItemStack) -> bool) -> inv::Found {
    inv::find_range(host, &|s| s.is_some_and(|s| s.count() > 0 && good(s)), from, to)
}

fn has_item(host: &dyn ClientHost, good: &dyn Fn(&ItemStack) -> bool) -> bool {
    find(host, 0, 35, good).found()
}

fn count_item(host: &dyn ClientHost, good: &dyn Fn(&ItemStack) -> bool) -> i32 {
    find(host, 0, 35, good).count as i32
}

fn count_id(host: &dyn ClientHost, id: &str) -> i32 {
    count_item(host, &|s| inv::id_of(host, s.item()).as_deref() == Some(id))
}

fn count_pickaxes(host: &dyn ClientHost) -> i32 {
    count_item(host, &|s| inv::id_of(host, s.item()).is_some_and(|id| is_pickaxe(&id)))
}

fn count_slots(host: &dyn ClientHost, good: &dyn Fn(&ItemStack) -> bool) -> i32 {
    (0..36).filter(|&i| inv::stack(host, i).is_some_and(|s| s.count() > 0 && good(&s))).count() as i32
}

fn empty_slots(host: &dyn ClientHost) -> i32 {
    (0..36).filter(|&i| inv::stack(host, i).is_none_or(|s| s.count() == 0)).count() as i32
}

fn creative(host: &dyn ClientHost) -> bool {
    interact::is_creative(host)
}

/// `player.position()`. The game can only be asked during the tick, so rendering and the key
/// handler get the tick's last answer.
fn position() -> [f64; 3] {
    thread_local! { static LAST: std::cell::Cell<[f64; 3]> = const { std::cell::Cell::new([0.0; 3]) }; }
    if let Some((p, _)) = interact::motion() {
        LAST.set(p);
    }
    LAST.get()
}

fn block_pos(p: [f64; 3]) -> Pos {
    p.map(|c| c.floor() as i32)
}

/// `MBlockPos.coerceBlockLevel`.
fn level_pos() -> Pos {
    let p = position();
    [p[0].floor() as i32, (p[1] + 0.5).floor() as i32, p[2].floor() as i32]
}

fn eye(host: &dyn ClientHost) -> [f64; 3] {
    interact::eye(host).map_or([0.0; 3], |(p, h)| [p[0], p[1] + h, p[2]])
}

fn center(p: Pos) -> [f64; 3] {
    p.map(|c| f64::from(c) + 0.5)
}

impl HighwayBuilder {
    // ---- blocks to place

    fn wanted(&self, block: &str) -> bool {
        self.blocks_to_place.get().iter().any(|b| b == block)
    }

    fn wants_obsidian(&self) -> bool {
        self.wanted("minecraft:obsidian")
    }

    fn is_trash(&self, id: &str) -> bool {
        self.trash_items.get().iter().any(|i| i == id)
    }

    fn placeable(&self, host: &dyn ClientHost, stack: &ItemStack) -> bool {
        place::block_of(host, stack).is_some_and(|b| self.wanted(&b))
    }

    /// Blocks to place, or ender chests while obsidian is one of them.
    fn material(&self, host: &dyn ClientHost, stack: &ItemStack) -> bool {
        place::block_of(host, stack).is_some_and(|b| {
            self.wanted(&b) || (self.wants_obsidian() && inv::id_of(host, stack.item()).as_deref() == Some("minecraft:ender_chest"))
        })
    }

    // ---- widths and positions

    fn width_left(&self) -> i32 {
        match self.width.get() {
            5 | 4 => 2,
            3 | 2 => 1,
            _ => 0,
        }
    }

    fn width_right(&self) -> i32 {
        match self.width.get() {
            5 => 2,
            4 | 3 => 1,
            _ => 0,
        }
    }

    fn front(&self) -> Vec<Pos> {
        let Some(d) = self.dir else { return Vec::new() };
        let (p, width, height) = (level_pos(), self.width.get(), self.height.get());
        let mut out = Vec::new();
        if d.diagonal() {
            for i in 0..2 {
                let (origin, columns) = if i == 0 {
                    (off(off(p, d.rotate_left(), 1), self.left, self.width_left() - 1), width - 1)
                } else {
                    (off(off(p, d, 1), self.left, self.width_left()), width)
                };
                for w in 0..columns {
                    for y in 0..height {
                        out.push(up(off(origin, self.right, w), y));
                    }
                }
            }
        } else {
            let origin = off(off(p, d, 1), self.left, self.width_left());
            for y in 0..height {
                for w in 0..width {
                    out.push(up(off(origin, self.right, w), y));
                }
            }
        }
        out
    }

    fn floor_blocks(&self) -> Vec<Pos> {
        let Some(d) = self.dir else { return Vec::new() };
        let (p, width) = (level_pos(), self.width.get());
        let mut out = Vec::new();
        if d.diagonal() {
            for i in 0..2 {
                let (origin, columns) = if i == 0 {
                    (off(off(up(p, -1), d.rotate_left(), 1), self.left, self.width_left() - 1), width - 1)
                } else {
                    (off(off(up(p, -1), d, 1), self.left, self.width_left()), width)
                };
                out.extend((0..columns).map(|w| off(origin, self.right, w)));
            }
        } else {
            let origin = up(off(off(p, d, 1), self.left, self.width_left()), -1);
            out.extend((0..width).map(|w| off(origin, self.right, w)));
        }
        out
    }

    /// `getRailings(state)`: the columns at both sides, at `state` (above it too for 1).
    fn railing_blocks(&self, state: i32) -> Vec<Pos> {
        let Some(d) = self.dir else { return Vec::new() };
        let p = level_pos();
        let top = if state == 1 { self.height.get() } else { state + 1 };
        let origins = if d.diagonal() {
            [
                off(off(p, d.rotate_left(), 1), self.left, self.width_left()),
                off(off(p, d.rotate_right(), 1), self.right, self.width_right()),
            ]
        } else {
            let p = off(p, d, 1);
            [off(p, self.left, self.width_left() + 1), off(p, self.right, self.width_right() + 1)]
        };
        origins.iter().flat_map(|&o| (state..top).map(move |y| up(o, y))).collect()
    }

    fn liquids(&self) -> Vec<Pos> {
        let Some(d) = self.dir else { return Vec::new() };
        let (p, width, height) = (level_pos(), self.width.get(), self.height.get());
        let above = self.mine_above_railings.get();
        let mut out = Vec::new();
        if d.diagonal() {
            for i in 0..2 {
                let (origin, columns) = if i == 0 {
                    (off(off(off(p, d, 1), d.rotate_left(), 1), self.left, self.width_left()), width + 1)
                } else {
                    (
                        off(off(p, d, 2), self.left, self.width_left() + i32::from(above)),
                        width + if above { 2 } else { 0 },
                    )
                };
                for w in 0..columns {
                    for y in 0..height + 1 {
                        // The outer top corners are left alone.
                        if i == i32::from(above) && y == height && (w == 0 || w == columns - 1) {
                            continue;
                        }
                        out.push(up(off(origin, self.right, w), y));
                    }
                }
            }
        } else {
            let origin = off(off(p, d, 2), self.left, self.width_left() + if above { 2 } else { 1 });
            let columns = width + if above { 2 } else { 0 } + 2;
            for y in 0..height + 1 {
                for w in 0..columns {
                    out.push(up(off(origin, self.right, w), y));
                }
            }
        }
        out
    }

    fn blockade(&self, mine: bool, kind: BlockadeType) -> Vec<Pos> {
        let Some(d) = self.dir else { return Vec::new() };
        let p = level_pos();
        let mut out = Vec::new();
        let first = if mine { -1 } else { 0 };
        let back = if d.diagonal() { d.rotate_left().rotate_left_skip_one() } else { d.opposite() };
        for i in first..kind.columns() {
            let base = off(p, back, 1);
            let (ahead, left) = (back.opposite(), if d.diagonal() { back.rotate_left_skip_one() } else { self.left });
            let right = if d.diagonal() { left.opposite() } else { self.right };
            let column = match i {
                -1 => base,
                0 => off(base, back, 1),
                1 => off(base, left, 1),
                2 => off(base, right, 1),
                3 => off(base, ahead, 2),
                4 => off(off(base, ahead, 1), left, 1),
                _ => off(off(base, ahead, 1), right, 1),
            };
            for y in 0..2 {
                // A one wide highway with railings has no lower side blocks.
                if !d.diagonal() && self.width.get() == 1 && self.railings.get() && i > 0 && y == 0 {
                    continue;
                }
                out.push(up(column, y));
            }
        }
        out
    }

    // ---- predicates

    fn can_mine(&self, host: &dyn ClientHost, pos: Pos, blocks_to_place_too: bool) -> bool {
        interact::can_break(host, pos) && (blocks_to_place_too || !self.wanted(&block_id(host, pos)))
    }

    fn in_range(&self, host: &dyn ClientHost, pos: Pos) -> bool {
        let r = self.place_range.get();
        utils::squared_distance(center(pos), eye(host)) <= r * r
    }

    fn can_place(&self, host: &dyn ClientHost, pos: Pos, liquids: bool) -> bool {
        if !self.in_range(host, pos) {
            return false;
        }
        if liquids { has_fluid(host, pos) } else { place::can_place(host, pos, true) }
    }

    // ---- lifecycle

    fn set_state(&mut self, m: &Module, host: &mut dyn ClientHost, state: State) {
        let last = self.state;
        self.set_state_from(m, host, state, last);
    }

    fn set_state_from(&mut self, m: &Module, host: &mut dyn ClientHost, state: State, last: State) {
        self.last = last;
        self.state = state;
        self.input = Input::default();
        if !self.stopped {
            self.start_state(m, host);
        }
    }

    fn disconnect(&self, host: &mut dyn ClientHost, message: &str) {
        let text = format!(
            "§7[§9Highway Builder§7] §c{message}\n§7Distance: §f{:.0}\n§7Blocks broken: §f{}\n§7Blocks placed: §f{}",
            utils::squared_distance(position(), self.start).sqrt(),
            self.blocks_broken,
            self.blocks_placed
        );
        let _ = host.disconnect(Some(mod_api::Text::literal(text)));
    }

    fn error(&mut self, m: &Module, host: &mut dyn ClientHost, message: &str) {
        m.error(host, message);
        m.queue_toggle();
        self.stopped = true;
        self.input = Input::default();
        if self.disconnect_on_toggle.get() {
            self.disconnect(host, message);
        }
    }

    /// Runs `act` at once, or with `rotate` in `Rotations.rotate`'s callback: after the movement
    /// packet that faces `pos`.
    fn facing(&self, host: &mut dyn ClientHost, pos: Pos, rotate: bool, act: impl Fn(&mut dyn ClientHost) + 'static) {
        match interact::angles_to(host, pos).filter(|_| rotate) {
            Some((yaw, pitch)) => crate::rotations::rotate_then(yaw, pitch, 0, act),
            None => act(host),
        }
    }

    fn break_facing(&self, host: &mut dyn ClientHost, pos: Pos) {
        self.facing(host, pos, self.rotation.get().mine(), move |host| {
            interact::break_block(host, pos, true);
        });
    }

    /// `BlockUtils.place` with the hotbar slot.
    fn place_slot(&self, host: &mut dyn ClientHost, pos: Pos, slot: i32, priority: i32, swap_back: bool) -> bool {
        let count = inv::stack(host, slot).map_or(0, |s| s.count() as u32);
        let rotate = self.rotation.get().place().then_some(priority);
        place::place_at(host, pos, inv::Found { slot, count }, rotate, true, true, swap_back)
    }

    fn set_view(&self, host: &mut dyn ClientHost, yaw: f32, pitch: Option<f32>) {
        let current = host.local_rotation().map_or(0.0, |r| r[1]);
        let _ = host.set_local_rotation(yaw, pitch.unwrap_or(current));
    }

    // ---- slots

    fn find_hotbar_slot(&mut self, m: &Module, host: &mut dyn ClientHost, replace_tools: bool) -> i32 {
        let mut trash = -1;
        let (mut with_blocks, mut least, mut least_count) = (0, -1, u32::MAX);
        for i in 0..9 {
            let stack = inv::stack(host, i);
            let id = id_of(host, &stack);
            let Some(stack) = stack.filter(|s| s.count() > 0) else { return i };
            if replace_tools && is_tool(&id) {
                return i;
            }
            if self.is_trash(&id) {
                trash = i;
            }
            if self.material(host, &stack) {
                with_blocks += 1;
                if (stack.count() as u32) < least_count {
                    least_count = stack.count() as u32;
                    least = i;
                }
            }
        }
        if trash != -1 {
            return trash;
        }
        if with_blocks > 0 {
            return least;
        }
        self.error(m, host, "No empty space in hotbar.");
        -1
    }

    fn move_to_hotbar(&mut self, m: &Module, host: &mut dyn ClientHost, good: &dyn Fn(&Self, &dyn ClientHost, &ItemStack) -> bool) -> i32 {
        let slot = find(host, 0, 8, &|s| good(self, host, s)).slot;
        if slot != -1 {
            return slot;
        }
        let hotbar = self.find_hotbar_slot(m, host, false);
        if hotbar == -1 {
            return -1;
        }
        let slot = find(host, 9, 35, &|s| good(self, host, s)).slot;
        if slot == -1 {
            return -1;
        }
        inv::move_(host, slot, hotbar);
        inv::drop_carried(host);
        hotbar
    }

    /// `AutoTool.getScore` with no enchantment preference.
    fn tool_score(&self, host: &dyn ClientHost, slot: i32, pos: Pos, block: &str, no_silk_touch: bool) -> f64 {
        let Some(stack) = inv::stack(host, slot).filter(|s| s.count() > 0) else { return -1.0 };
        if no_silk_touch && inv::has_enchantment(&stack, "minecraft:silk_touch") {
            return -1.0;
        }
        if self.dont_break_tools.get() {
            let max = number(host, &stack, "minecraft:max_damage");
            let damage = number(host, &stack, "minecraft:damage");
            // The percentage is divided as integers there.
            if max - damage <= max * i64::from(self.break_durability.get() / 100) {
                return -1.0;
            }
        }
        let id = inv::id_of(host, stack.item()).unwrap_or_default();
        if !is_tool(&id) {
            return -1.0;
        }
        let (correct, speed) = interact::tool(slot as u8, pos);
        let shears = id == "minecraft:shears" && block.ends_with("_leaves");
        if !correct && !(shears || block.ends_with("_wool")) {
            return -1.0;
        }
        f64::from(speed) * 1000.0
            + ["minecraft:unbreaking", "minecraft:efficiency", "minecraft:mending"]
                .iter()
                .map(|e| enchantment_level(host, &stack, e) as f64)
                .sum::<f64>()
    }

    fn best_tool(&mut self, m: &Module, host: &mut dyn ClientHost, pos: Pos, block: &str, no_silk_touch: bool) -> i32 {
        if creative(host) {
            return inv::selected(host);
        }
        let (mut best_score, mut best) = (-1.0, -1);
        for i in 0..36 {
            let score = self.tool_score(host, i, pos, block, no_silk_touch);
            if score > best_score {
                best_score = score;
                best = i;
            }
        }
        if best == -1 {
            return inv::selected(host);
        }
        let Some(stack) = inv::stack(host, best) else { return inv::selected(host) };
        if inv::id_of(host, stack.item()).is_some_and(|id| is_pickaxe(&id)) {
            let count = count_pickaxes(host);
            let max = number(host, &stack, "minecraft:max_damage");
            let left = max - number(host, &stack, "minecraft:damage");
            if count <= self.save_pickaxes.get()
                && !(self.task.pickaxes && left > max * i64::from(self.break_durability.get() / 100))
            {
                if !self.task.pickaxes && (self.search_ender_chest.get() || self.search_shulkers.get()) {
                    self.set_task(m, host, 1);
                } else {
                    let needed = self.save_pickaxes.get() + 1;
                    self.error(m, host, &format!("Found less than the minimum amount of pickaxes required: {count}/{needed}"));
                }
                return -1;
            }
        }
        if best < 9 {
            return best;
        }
        let hotbar = self.find_hotbar_slot(m, host, true);
        if hotbar == -1 {
            return -1;
        }
        inv::move_(host, best, hotbar);
        inv::drop_carried(host);
        hotbar
    }

    fn blocks_slot(&mut self, m: &Module, host: &mut dyn ClientHost) -> i32 {
        let slot = self.move_to_hotbar(m, host, &|b, host, s| b.placeable(host, s));
        if slot != -1 || self.stopped {
            return slot;
        }
        if self.mine_ender_chests.get() && self.wants_obsidian() && count_id(host, "minecraft:ender_chest") > self.save_echests.get() {
            self.set_state(m, host, State::MineEnderChests);
        } else if self.search_ender_chest.get() || self.search_shulkers.get() {
            self.set_task(m, host, 0);
        } else {
            self.error(m, host, "Out of blocks to place.");
        }
        -1
    }

    fn blocks_slot_trash_first(&mut self, m: &Module, host: &mut dyn ClientHost) -> i32 {
        let slot = self.move_to_hotbar(m, host, &|b, host, s| {
            place::block_of(host, s).is_some() && b.is_trash(&inv::id_of(host, s.item()).unwrap_or_default())
        });
        if slot != -1 || self.stopped { slot } else { self.blocks_slot(m, host) }
    }

    fn set_task(&mut self, m: &Module, host: &mut dyn ClientHost, kind: u8) {
        self.task = RestockTask { materials: kind == 0, pickaxes: kind == 1, food: kind == 2 };
        self.set_state(m, host, State::Restock);
        let item = self.task.item();
        m.info(host, &format!("Starting new restock task for {item}"));
    }

    // ---- mining and placing

    fn double_delta(host: &dyn ClientHost, pos: Pos) -> f32 {
        interact::break_delta(inv::selected(host) as u8, pos)
    }

    fn progress(&self, block: &DoubleMine) -> f64 {
        let start = if block.packet { block.packet_start } else { block.normal_start };
        f64::from(block.delta) * (self.tick_count - start + 1) as f64
    }

    fn start_double(&self, mut block: DoubleMine) -> DoubleMine {
        interact::destroy_action(block.pos, block.face, 0);
        block.normal_start = self.tick_count;
        block
    }

    fn new_double(&self, host: &dyn ClientHost, pos: Pos) -> DoubleMine {
        DoubleMine {
            pos,
            block: block_id(host, pos),
            face: interact::direction(host, pos),
            packet: false,
            normal_start: 0,
            packet_start: 0,
            delta: Self::double_delta(host, pos),
        }
    }

    fn should_remove(&self, host: &dyn ClientHost, block: &DoubleMine) -> bool {
        let near = [0, 1, 2].map(|i| f64::from(block.pos[i] + block.face[i]));
        let distance = !block.packet && !interact::within_reach(host, near);
        let start = if block.packet { block.packet_start } else { block.normal_start };
        distance || (self.progress(block) > 2.0 && self.tick_count - start > 60)
    }

    fn tick_double_mine(&mut self, host: &mut dyn ClientHost) {
        if let Some(mut block) = self.normal_mining.take() {
            let same = block_id(host, block.pos) == block.block;
            if same {
                block.delta = Self::double_delta(host, block.pos);
            }
            if self.should_remove(host, &block) {
                interact::destroy_action(block.pos, block.face, 2);
                self.rate_limited = true;
            } else if !same {
                self.blocks_broken += 1;
                self.count += 1;
                self.rate_limited = false;
            } else {
                if self.progress(&block) >= if self.fast_break.get() { 0.7 } else { 1.0 } {
                    interact::destroy_action(block.pos, block.face, 3);
                }
                self.normal_mining = Some(block);
            }
            interact::attack_swing(true);
        }
        if let Some(mut block) = self.packet_mining.take() {
            let same = block_id(host, block.pos) == block.block;
            if same {
                block.delta = Self::double_delta(host, block.pos);
            }
            if self.should_remove(host, &block) {
            } else if !same {
                self.blocks_broken += 1;
                self.count += 1;
            } else {
                self.packet_mining = Some(block);
            }
        }
    }

    fn double_mine_blocks(&mut self, host: &mut dyn ClientHost, blocks: &mut VecDeque<Pos>) {
        if self.break_timer > 0 {
            return;
        }
        if self.normal_mining.is_none() {
            let Some(pos) = blocks.pop_front() else { return };
            let block = self.new_double(host, pos);
            self.normal_mining = Some(self.start_double(block));
            self.break_timer = self.break_delay.get();
            if self.break_timer > 0 {
                return;
            }
        }
        if self.rate_limited {
            return;
        }
        if self.packet_mining.is_none() {
            let Some(pos) = blocks.pop_front() else { return };
            let block = self.new_double(host, pos);
            if let Some(mut old) = self.normal_mining.take() {
                old.packet = true;
                old.packet_start = self.tick_count;
                interact::destroy_action(old.pos, old.face, 3);
                self.packet_mining = Some(old);
            }
            self.normal_mining = Some(self.start_double(block));
            self.break_timer = self.break_delay.get();
        }
    }

    fn mine(&mut self, m: &Module, host: &mut dyn ClientHost, blocks: Vec<Pos>, blocks_to_place_too: bool, next: State, last: State) {
        let mut breaking = false;
        let mut finished = false;
        if self.double_mine.get() {
            let mut list: VecDeque<Pos> = blocks
                .iter()
                .copied()
                .filter(|&p| {
                    self.can_mine(host, p, blocks_to_place_too)
                        && !interact::can_insta_break(host, p)
                        && self.normal_mining.as_ref().is_none_or(|b| b.pos != p)
                        && self.packet_mining.as_ref().is_none_or(|b| b.pos != p)
                })
                .collect();
            if let Some(&peek) = list.front() {
                let block = block_id(host, peek);
                let slot = self.best_tool(m, host, peek, &block, false);
                if slot == -1 || self.stopped {
                    return;
                }
                inv::swap(host, slot, false);
                self.double_mine_blocks(host, &mut list);
            }
            if let Some((pos, block)) = self.normal_mining.as_ref().or(self.packet_mining.as_ref()).map(|b| (b.pos, b.block.clone())) {
                let slot = self.best_tool(m, host, pos, &block, false);
                if slot == -1 || self.stopped {
                    return;
                }
                inv::swap(host, slot, false);
                return;
            }
        }
        for (i, &pos) in blocks.iter().enumerate() {
            if self.count >= self.blocks_per_tick.get() || self.break_timer > 0 {
                return;
            }
            let block = block_id(host, pos);
            if is_air(&block) || (!blocks_to_place_too && self.wanted(&block)) {
                continue;
            }
            let slot = self.best_tool(m, host, pos, &block, false);
            if slot == -1 || self.stopped {
                return;
            }
            inv::swap(host, slot, false);
            let rotate = self.rotation.get().mine();
            let multi = self.blocks_per_tick.get() > 1 && interact::can_insta_break(host, pos) && !rotate;
            let instant = interact::can_insta_break(host, pos);
            if interact::can_break(host, pos) {
                self.break_facing(host, pos);
                breaking = true;
                self.break_timer = self.break_delay.get();
                if self.last_breaking != pos {
                    self.last_breaking = pos;
                    self.blocks_broken += 1;
                }
                self.count += 1;
                if !multi {
                    break;
                }
            }
            if i + 1 == blocks.len() && instant {
                finished = true;
            }
        }
        if finished || !breaking {
            self.set_state_from(m, host, next, last);
        }
    }

    fn place_blocks(&mut self, m: &Module, host: &mut dyn ClientHost, blocks: Vec<Pos>, slot: i32, next: State, one_at_a_time: bool) {
        let mut placed = false;
        let mut finished = false;
        let per_tick = if one_at_a_time { 1 } else { self.placements_per_tick.get() };
        for (i, &pos) in blocks.iter().enumerate() {
            if self.count >= per_tick || self.place_timer > 0 {
                return;
            }
            if !self.in_range(host, pos) {
                continue;
            }
            if self.place_slot(host, pos, slot, 0, true) {
                placed = true;
                self.blocks_placed += 1;
                self.place_timer = self.place_delay.get();
                self.count += 1;
                if self.placements_per_tick.get() == 1 {
                    break;
                }
            }
            if i + 1 == blocks.len() {
                finished = true;
            }
        }
        if finished || !placed {
            self.set_state(m, host, next);
        }
    }

    // ---- states

    fn start_state(&mut self, m: &Module, host: &mut dyn ClientHost) {
        match self.state {
            State::Center => {
                let p = position();
                let block = block_pos(p);
                let at = [f64::from(block[0]) + 0.5, f64::from(block[1]), f64::from(block[2]) + 0.5];
                if utils::squared_distance(p, at) < 0.1 * 0.1 {
                    self.stop_centering(m, host);
                }
            }
            State::Forward => {
                self.check_tasks(m, host);
                if self.state == State::Forward && !self.stopped {
                    if let Some(d) = self.dir {
                        self.set_view(host, d.yaw(), None);
                    }
                }
            }
            State::MineFront | State::MineFloor | State::MineRailings | State::MineAboveRailings => self.tick_state(m, host),
            State::PlaceCornerBlock | State::PlaceRailings | State::PlaceFloor => self.tick_state(m, host),
            State::ThrowOutTrash => {
                let mut biggest = 0;
                for i in 0..36 {
                    let stack = inv::stack(host, i);
                    let id = id_of(host, &stack);
                    let Some(stack) = stack else { continue };
                    if place::block_of(host, &stack).is_some() && self.is_trash(&id) && stack.count() as u32 > biggest {
                        biggest = stack.count() as u32;
                        self.skip_slot = i;
                        if biggest >= 64 {
                            break;
                        }
                    }
                }
                if biggest == 0 {
                    self.skip_slot = -1;
                }
                self.timer_enabled = false;
                self.first_tick = true;
                self.threw_items = false;
            }
            State::MineEnderChests => self.start_ender_chests(m, host),
            State::Restock => self.start_restock(m, host),
            State::MineShulkerBlockade => {
                self.shulker_stopping = false;
                if self.last == State::MineShulkerBlockade {
                    self.shulker_stopping = true;
                    self.shulker_stop_timer = 12;
                }
            }
            State::DefuseCrystalTraps => {
                let bow = find(host, 0, 40, &|s| inv::id_of(host, s.item()).as_deref() == Some("minecraft:bow")).found();
                let arrow = find(host, 0, 40, &|s| inv::id_of(host, s.item()).is_some_and(|i| i.ends_with("arrow"))).found();
                if !bow || (!arrow && !creative(host)) {
                    self.no_bow(m, host);
                }
                self.shots = 0;
                self.cooldown = 0;
                self.target = None;
            }
            _ => {}
        }
    }

    fn tick_state(&mut self, m: &Module, host: &mut dyn ClientHost) {
        match self.state {
            State::Center => self.tick_center(m, host),
            State::Forward => {
                self.check_tasks(m, host);
                if self.state == State::Forward {
                    self.input.forward = true;
                }
            }
            State::ReLevel => self.tick_relevel(m, host),
            State::FillLiquids => {
                let slot = self.blocks_slot_trash_first(m, host);
                if slot == -1 {
                    return;
                }
                let blocks = self.liquids().into_iter().filter(|&p| has_fluid(host, p)).collect();
                self.place_blocks(m, host, blocks, slot, State::Forward, false);
            }
            State::MineFront => {
                let blocks = self.front();
                self.mine(m, host, blocks, true, State::Forward, State::MineFront);
            }
            State::MineFloor => {
                let blocks = self.floor_blocks();
                self.mine(m, host, blocks, false, State::Forward, State::MineFloor);
            }
            State::MineRailings => {
                let blocks = self.railing_blocks(0);
                self.mine(m, host, blocks, false, State::Forward, State::MineRailings);
            }
            State::MineAboveRailings => {
                let blocks = self.railing_blocks(1);
                self.mine(m, host, blocks, true, State::Forward, State::MineAboveRailings);
            }
            State::PlaceCornerBlock => {
                let slot = self.blocks_slot_trash_first(m, host);
                if slot != -1 {
                    let blocks = self.railing_blocks(-1);
                    self.place_blocks(m, host, blocks, slot, State::Forward, false);
                }
            }
            State::PlaceRailings | State::PlaceFloor => {
                let railings = self.state == State::PlaceRailings;
                let slot = self.blocks_slot(m, host);
                if slot != -1 {
                    let blocks = if railings { self.railing_blocks(0) } else { self.floor_blocks() };
                    self.place_blocks(m, host, blocks, slot, State::Forward, false);
                }
            }
            State::ThrowOutTrash => self.tick_throw_out(m, host),
            State::PlaceEChestBlockade => {
                let slot = self.blocks_slot_trash_first(m, host);
                if slot != -1 {
                    let blocks = self.blockade(false, self.blockade_type.get());
                    self.place_blocks(m, host, blocks, slot, State::MineEnderChests, true);
                }
            }
            State::MineEChestBlockade => {
                let blocks = self.blockade(true, self.blockade_type.get());
                self.mine(m, host, blocks, true, State::Center, State::Forward);
            }
            State::MineEnderChests => self.tick_ender_chests(m, host),
            State::Restock => self.tick_restock(m, host),
            State::PlaceShulkerBlockade => {
                let slot = self.blocks_slot_trash_first(m, host);
                if slot != -1 {
                    let blocks = self.blockade(false, BlockadeType::Shulker);
                    self.place_blocks(m, host, blocks, slot, State::Restock, true);
                }
            }
            State::MineShulkerBlockade => {
                if !self.shulker_stopping {
                    let blocks = self.blockade(true, self.blockade_type.get());
                    self.mine(m, host, blocks, true, State::MineShulkerBlockade, State::MineShulkerBlockade);
                } else {
                    self.shulker_stop_timer -= 1;
                    if self.shulker_stop_timer <= 0 {
                        self.set_state_from(m, host, State::ThrowOutTrash, State::Forward);
                    }
                }
            }
            State::DefuseCrystalTraps => self.tick_crystals(m, host),
        }
    }

    fn stop_centering(&mut self, m: &Module, host: &mut dyn ClientHost) {
        self.input = Input::default();
        let p = position();
        let x = (p[0] as i64) as f64 + if p[0] < 0.0 { -0.5 } else { 0.5 };
        let z = (p[2] as i64) as f64 + if p[2] < 0.0 { -0.5 } else { 0.5 };
        interact::set_position([x, p[1], z]);
        let last = self.last;
        self.set_state(m, host, last);
    }

    fn tick_center(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let p = position();
        let x = (p[0] - (p[0] as i64) as f64).abs() - 0.5;
        let z = (p[2] - (p[2] as i64) as f64).abs() - 0.5;
        let (near_x, near_z) = (x.abs() <= 0.1, z.abs() <= 0.1);
        if near_x && near_z {
            self.stop_centering(m, host);
            return;
        }
        self.set_view(host, 0.0, None);
        if !near_z {
            self.input.forward = z < 0.0;
            self.input.backward = z > 0.0;
            if p[2] < 0.0 {
                std::mem::swap(&mut self.input.forward, &mut self.input.backward);
            }
        }
        if !near_x {
            self.input.right = x > 0.0;
            self.input.left = x < 0.0;
            if p[0] < 0.0 {
                std::mem::swap(&mut self.input.right, &mut self.input.left);
            }
        }
        self.input.sneak = true;
    }

    fn check_tasks(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let mine = |b: &Self, host: &dyn ClientHost, list: Vec<Pos>, all: bool| list.iter().any(|&p| b.can_mine(host, p, all));
        let place = |b: &Self, host: &dyn ClientHost, list: Vec<Pos>, liquids: bool| list.iter().any(|&p| b.can_place(host, p, liquids));
        let next = if self.destroy_crystal_traps.get() && !self.trap_crystals(host).is_empty() {
            State::DefuseCrystalTraps
        } else if place(self, host, self.liquids(), true) {
            State::FillLiquids
        } else if mine(self, host, self.front(), true) {
            State::MineFront
        } else if self.floor.get() == Floor::Replace && mine(self, host, self.floor_blocks(), false) {
            State::MineFloor
        } else if self.railings.get() && mine(self, host, self.railing_blocks(0), false) {
            State::MineRailings
        } else if self.mine_above_railings.get() && mine(self, host, self.railing_blocks(1), true) {
            State::MineAboveRailings
        } else if self.railings.get() && place(self, host, self.railing_blocks(0), false) {
            if self.corner_block.get() && place(self, host, self.railing_blocks(-1), false) {
                State::PlaceCornerBlock
            } else {
                State::PlaceRailings
            }
        } else if place(self, host, self.floor_blocks(), false) {
            State::PlaceFloor
        } else {
            return;
        };
        self.set_state(m, host, next);
    }

    /// The end crystals 12 to 24 blocks away in sight, nearest first.
    fn trap_crystals(&self, host: &dyn ClientHost) -> Vec<(u32, [f64; 3])> {
        let me = position();
        let mut out: Vec<(u32, [f64; 3])> = interact::crystals()
            .into_iter()
            .filter(|&(id, at)| {
                let d = utils::squared_distance(me, at);
                d > 12.0 * 12.0
                    && d <= 24.0 * 24.0
                    && !self.ignore_crystals.contains(&id)
                    && host
                        .client_session()
                        .client_level()
                        .and_then(|l| {
                            let to = [at[0], at[1] + 0.5, at[2]];
                            l.clip(host, eye(host), to, mod_api::ClipBlock::Collider, mod_api::ClipFluid::None)
                        })
                        .is_some_and(|h| h.miss)
            })
            .collect();
        out.sort_by(|a, b| utils::squared_distance(me, a.1).total_cmp(&utils::squared_distance(me, b.1)));
        out
    }

    fn tick_relevel(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let Some((p, velocity)) = interact::motion() else { return };
        let start_block = block_pos(self.start);
        let own = block_pos(p);
        let mut pos = [own[0], (p[1] + velocity[1] - 0.75).floor() as i32, own[2]];
        if pos[1] >= own[1] {
            pos[1] = own[1] - 1;
        }
        if pos[1] >= start_block[1] {
            pos[1] = start_block[1] - 1;
        }
        if p[1] > self.start[1] - 0.5 && !replaceable(host, pos) {
            self.input.jump = false;
            if self.relevel_timer > 0 {
                self.relevel_timer -= 1;
            } else {
                self.set_state(m, host, State::Forward);
                self.relevel_timer = 30;
            }
            return;
        }
        if self.place_timer > 0 {
            return;
        }
        if self.relevel_timer < 30 {
            self.relevel_timer = 30;
        }
        self.input.jump = true;
        let mut slot = -1;
        if pos[1] == start_block[1] - 1 {
            slot = self.move_to_hotbar(m, host, &|b, host, s| b.placeable(host, s));
        }
        if slot == -1 {
            slot = self.move_to_hotbar(m, host, &|b, host, s| {
                place::block_of(host, s).is_some() && b.is_trash(&inv::id_of(host, s.item()).unwrap_or_default())
            });
            if slot == -1 {
                slot = self.move_to_hotbar(m, host, &|b, host, s| b.placeable(host, s));
            }
            if slot == -1 {
                slot = self.move_to_hotbar(m, host, &|_, host, s| {
                    let id = inv::id_of(host, s.item()).unwrap_or_default();
                    place::block_of(host, s).is_some_and(|block| {
                        !is_shulker(&id) && full_block(host, &block) && (!is_falling(&block) || !replaceable(host, pos))
                    })
                });
            }
            if slot == -1 {
                return;
            }
        }
        if self.place_slot(host, pos, slot, 100, false) {
            if self.render_place.get() {
                renderer::render_ticking_block(pos, self.place_side_color.get(), self.place_line.get(), self.place_shape.get(), 5);
            }
            self.place_timer = self.place_delay.get();
        }
    }

    fn tick_throw_out(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if self.timer_enabled {
            if self.throw_timer > 0 {
                self.throw_timer -= 1;
            } else {
                let last = self.last;
                self.set_state(m, host, last);
            }
            return;
        }
        if let Some(d) = self.dir {
            self.set_view(host, d.opposite().yaw(), Some(-25.0));
        }
        if self.first_tick {
            self.first_tick = false;
            return;
        }
        if inv::menu(host).and_then(|menu| menu.carried(host)).flatten().is_some() {
            inv::drop_carried(host);
            return;
        }
        for i in 0..36 {
            if i == self.skip_slot {
                continue;
            }
            let stack = inv::stack(host, i);
            let id = id_of(host, &stack);
            let Some(stack) = stack.filter(|s| s.count() > 0) else { continue };
            if self.is_trash(&id) {
                inv::drop_slot(host, i, true);
                self.threw_items = true;
                return;
            }
            if self.eject_useless_shulkers.get() && is_shulker(&id) {
                let keep = contents(host, &stack).into_iter().flatten().flatten().any(|s| {
                    self.material(host, &s)
                        || inv::id_of(host, s.item()).is_some_and(|i| is_pickaxe(&i))
                        || is_edible(host, &s)
                });
                if !keep {
                    inv::drop_slot(host, i, true);
                    self.threw_items = true;
                    return;
                }
            }
        }
        self.timer_enabled = true;
        self.throw_timer = if self.threw_items { 10 } else { 1 };
    }

    fn behind(&self) -> Dir {
        let d = self.dir.unwrap_or(Dir(0));
        if d.diagonal() { d.rotate_left().rotate_left_skip_one() } else { d.opposite() }
    }

    fn container_pos(&self) -> Pos {
        off(block_pos(position()), self.behind(), 1)
    }

    fn start_ender_chests(&mut self, m: &Module, host: &mut dyn ClientHost) {
        match self.last {
            State::Center => return self.set_state(m, host, State::ThrowOutTrash),
            State::ThrowOutTrash => return self.set_state(m, host, State::PlaceEChestBlockade),
            State::PlaceEChestBlockade => {}
            _ => return self.set_state(m, host, State::Center),
        }
        let empty = empty_slots(host);
        if empty == 0 {
            self.error(m, host, "No empty slots.");
            return;
        }
        self.minimum_obsidian = (empty - self.min_empty.get()).max(1) * 64;
        self.first = true;
        self.move_timer = 0;
        self.timeout = 0;
        self.echest_stopping = false;
        self.primed = false;
    }

    /// The obsidian lying in the block the chests are mined at.
    fn obsidian_on_ground(&self, host: &dyn ClientHost, pos: Pos) -> i32 {
        let mut total = 0;
        for e in utils::entities(host) {
            let Some((stack, _)) = crate::mobs::dropped_item(host, e) else { continue };
            let Some(at) = utils::lerped_position(host, e, 1.0) else { continue };
            // An item's box is a quarter block wide and tall.
            let inside = at[0] + 0.125 > f64::from(pos[0])
                && at[0] - 0.125 < f64::from(pos[0] + 1)
                && at[2] + 0.125 > f64::from(pos[2])
                && at[2] - 0.125 < f64::from(pos[2] + 1)
                && at[1] + 0.25 > f64::from(pos[1])
                && at[1] < f64::from(pos[1] + 2);
            if inside && inv::id_of(host, stack.item()).as_deref() == Some("minecraft:obsidian") {
                total += stack.count() as i32;
            }
        }
        total
    }

    /// A chest or shulker box screen is up.
    fn open_container(host: &dyn ClientHost) -> bool {
        host.current_screen()
            .and_then(|s| s.menu)
            .is_some_and(|m| m.to_string().ends_with("generic_9x3") || m.to_string().ends_with("shulker_box"))
    }

    /// Its contents have arrived since the block was used (the client's menu has no container id
    /// to compare with the packet's).
    fn container_ready() -> bool {
        interact::contents_received(None) > 0
    }

    fn interact_with(&self, host: &mut dyn ClientHost, pos: Pos) {
        interact::contents_received(Some(-1));
        self.facing(host, pos, self.rotation.get().place(), move |_| {
            place::interact(pos, [0, 1, 0], center(pos), false, true);
        });
    }

    fn tick_ender_chests(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if self.echest_stopping {
            if self.echest_stop_timer > 0 {
                self.echest_stop_timer -= 1;
            } else {
                self.set_state(m, host, State::MineEChestBlockade);
            }
            return;
        }
        let back = self.behind();
        let pos = self.container_pos();
        if self.move_timer > 0 {
            self.set_view(host, back.yaw(), None);
            self.input.forward = self.move_timer > 2;
            self.move_timer -= 1;
            return;
        }
        let have = self.obsidian_on_ground(host, pos) + count_id(host, "minecraft:obsidian");
        if have >= self.minimum_obsidian {
            self.echest_stopping = true;
            self.echest_stop_timer = 12;
            return;
        }
        let block = block_id(host, pos);
        if block == "minecraft:ender_chest" {
            if Self::open_container(host) {
                if !Self::container_ready() {
                    return;
                }
                host.close_screen();
                // The memory takes the contents as the screen closes.
                echest_tick(&*host);
            }
            if echest_items().is_none() {
                self.interact_with(host, pos);
                return;
            }
            if self.first {
                self.move_timer = 8;
                self.first = false;
                return;
            }
            let slot = self.best_tool(m, host, pos, &block, true);
            if self.stopped {
                return;
            }
            if slot == -1 {
                self.error(m, host, "Cannot find pickaxe without silk touch to mine ender chests.");
                return;
            }
            inv::swap(host, slot, false);
            let rotate = self.rotation.get().mine();
            if self.rebreak_echests.get() && self.primed {
                self.timeout += 1;
                if self.timeout > 60 {
                    self.primed = false;
                    self.timeout = 0;
                    return;
                }
                if self.echest_rebreak_timer > 0 {
                    self.echest_rebreak_timer -= 1;
                    return;
                }
                self.echest_rebreak_timer = self.rebreak_delay.get();
                self.facing(host, pos, rotate, move |host| {
                    interact::destroy_action(pos, interact::direction(host, pos), 3);
                });
            } else {
                self.break_facing(host, pos);
            }
        } else {
            let slot = self.move_to_hotbar(m, host, &|_, host, s| {
                inv::id_of(host, s.item()).as_deref() == Some("minecraft:ender_chest")
            });
            if self.stopped {
                return;
            }
            if slot == -1 || count_id(host, "minecraft:ender_chest") <= self.save_echests.get() {
                self.echest_stopping = true;
                self.echest_stop_timer = 12;
                return;
            }
            if count_pickaxes(host) <= self.save_pickaxes.get() && (self.search_ender_chest.get() || self.search_shulkers.get()) {
                self.set_task(m, host, 1);
            }
            if !self.first {
                self.primed = true;
            }
            self.place_slot(host, pos, slot, 0, true);
            self.timeout = 0;
        }
    }

    /// A shulker box holding something the task wants.
    fn useful_shulker(&self, host: &dyn ClientHost, stack: &ItemStack) -> bool {
        if !inv::id_of(host, stack.item()).is_some_and(|id| is_shulker(&id)) {
            return false;
        }
        contents(host, stack).into_iter().flatten().flatten().any(|s| {
            (self.task.materials && self.material(host, &s))
                || (self.task.pickaxes && inv::id_of(host, s.item()).is_some_and(|i| is_pickaxe(&i)))
                || (self.task.food && is_edible(host, &s))
        })
    }

    fn start_restock(&mut self, m: &Module, host: &mut dyn ClientHost) {
        self.restock_slot = -1;
        if self.task.inactive() {
            self.set_state(m, host, State::Forward);
            return;
        }
        if !matches!(self.last, State::Center | State::ThrowOutTrash | State::PlaceShulkerBlockade | State::Restock) {
            self.set_state(m, host, State::Center);
            return;
        } else if self.last == State::Center {
            self.set_state(m, host, State::ThrowOutTrash);
            return;
        }
        let mut slot = -1;
        if self.search_shulkers.get() {
            slot = self.move_to_hotbar(m, host, &|b, host, s| b.useful_shulker(host, s));
            if slot != -1 && self.last != State::PlaceShulkerBlockade {
                self.set_state(m, host, State::PlaceShulkerBlockade);
                return;
            }
        }
        if slot == -1 && self.search_ender_chest.get() && count_id(host, "minecraft:ender_chest") > 0 {
            let remembered = echest_items();
            let mut stop = remembered.is_some();
            for stack in remembered.into_iter().flatten().flatten() {
                let id = inv::id_of(host, stack.item()).unwrap_or_default();
                if (self.task.materials && self.material(host, &stack))
                    || (self.task.pickaxes && is_pickaxe(&id))
                    || (self.task.food && is_edible(host, &stack))
                    || (self.search_shulkers.get() && self.useful_shulker(host, &stack))
                {
                    stop = false;
                    break;
                }
            }
            if !stop {
                slot = self.move_to_hotbar(m, host, &|_, host, s| {
                    inv::id_of(host, s.item()).as_deref() == Some("minecraft:ender_chest")
                });
            }
        }
        if self.stopped {
            return;
        }
        if slot == -1 {
            let occurred = (self.task.materials
                && (has_item(host, &|s| self.placeable(host, s))
                    || self.wants_obsidian() && count_id(host, "minecraft:ender_chest") > self.save_echests.get()))
                || (self.task.pickaxes && count_pickaxes(host) > self.save_pickaxes.get())
                || (self.task.food && has_item(host, &|s| is_edible(host, s)));
            if occurred {
                self.set_state_from(m, host, State::ThrowOutTrash, State::Forward);
            } else {
                let item = self.task.item();
                self.error(m, host, &format!("Unable to perform restock for '{item}'."));
            }
            return;
        }
        let restock_slots = empty_slots(host) - self.min_empty.get();
        if restock_slots <= 0 {
            self.error(m, host, "No empty slots for restocking items.");
            return;
        }
        self.restock_slot = slot;
        self.minimum_slots = if self.task.materials { restock_slots } else { 1 };
        self.break_container = block_id(host, self.container_pos()) == "minecraft:ender_chest";
        self.indicate_stopping = false;
        self.delay_timer = self.inventory_delay.get();
    }

    fn grab(&self, host: &mut dyn ClientHost, good: &dyn Fn(&ItemStack) -> bool) -> bool {
        let Some(menu) = inv::menu(host) else { return false };
        for i in 0..27 {
            if menu.slot(host, i).flatten().is_some_and(|s| s.count() > 0 && good(&s)) {
                inv::shift_click_id(host, i);
                return true;
            }
        }
        false
    }

    fn restock_items(&self, host: &mut dyn ClientHost) -> bool {
        if self.task.materials {
            let wanted = self.blocks_to_place.get();
            if self.grab_block(host, &wanted) {
                return true;
            }
            if self.wants_obsidian() && self.grab_id(host, &|id| id == "minecraft:ender_chest") {
                return true;
            }
        }
        if self.task.pickaxes && self.grab_id(host, &|id| is_pickaxe(id)) {
            return true;
        }
        if self.task.food {
            let Some(menu) = inv::menu(host) else { return false };
            let slot = (0..27).find(|&i| menu.slot(host, i).flatten().is_some_and(|s| is_edible(host, &s)));
            if let Some(i) = slot {
                inv::shift_click_id(host, i);
                return true;
            }
        }
        false
    }

    fn grab_block(&self, host: &mut dyn ClientHost, wanted: &[String]) -> bool {
        let Some(menu) = inv::menu(host) else { return false };
        let slot = (0..27).find(|&i| {
            menu.slot(host, i).flatten().and_then(|s| place::block_of(host, &s)).is_some_and(|b| wanted.contains(&b))
        });
        slot.map(|i| inv::shift_click_id(host, i)).is_some()
    }

    fn grab_id(&self, host: &mut dyn ClientHost, good: &dyn Fn(&str) -> bool) -> bool {
        let Some(menu) = inv::menu(host) else { return false };
        let slot = (0..27).find(|&i| {
            menu.slot(host, i).flatten().and_then(|s| inv::id_of(host, s.item())).is_some_and(|id| good(&id))
        });
        slot.map(|i| inv::shift_click_id(host, i)).is_some()
    }

    fn handle_container_block(&mut self, m: &Module, host: &mut dyn ClientHost, pos: Pos) {
        if self.break_container {
            let block = block_id(host, pos);
            let slot = self.best_tool(m, host, pos, &block, false);
            if slot == -1 || self.stopped {
                return;
            }
            inv::swap(host, slot, false);
            self.break_facing(host, pos);
        } else {
            self.interact_with(host, pos);
            self.delay_timer = self.inventory_delay.get();
        }
    }

    fn tick_restock(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let slot = self.restock_slot;
        if slot == -1 {
            self.error(m, host, "Invalid restocking action.");
            return;
        }
        if self.indicate_stopping && !self.break_container {
            if self.restock_stop_timer > 0 {
                self.restock_stop_timer -= 1;
            } else if self.last == State::PlaceShulkerBlockade {
                self.set_state(m, host, State::MineShulkerBlockade);
            } else {
                self.set_state_from(m, host, State::ThrowOutTrash, State::Forward);
            }
            return;
        }
        if self.task.inactive() {
            self.set_state(m, host, State::Forward);
            return;
        }
        if self.delay_timer > 0 {
            self.delay_timer -= 1;
            return;
        }
        let mut pulled = 0;
        if self.task.materials {
            pulled += count_slots(host, &|s| self.placeable(host, s));
            if self.wants_obsidian() {
                pulled += ((count_id(host, "minecraft:ender_chest") - self.save_echests.get()) * 8) / 64;
            }
        }
        if self.task.pickaxes {
            pulled += count_slots(host, &|s| inv::id_of(host, s.item()).is_some_and(|i| is_pickaxe(&i))) - self.save_pickaxes.get();
        }
        if self.task.food {
            pulled += count_slots(host, &|s| is_edible(host, s));
        }
        if pulled >= self.minimum_slots && !self.indicate_stopping {
            self.indicate_stopping = true;
            self.break_container = true;
            self.restock_stop_timer = 12;
            if host.current_screen().is_some() {
                host.close_screen();
            }
            return;
        }
        let pos = self.container_pos();
        let block = block_id(host, pos);
        let shulker = is_shulker(&block);
        if shulker || block == "minecraft:ender_chest" {
            let search = if shulker { self.search_shulkers.get() } else { self.search_ender_chest.get() };
            if Self::open_container(host) {
                if !Self::container_ready() {
                    return;
                }
                if self.restock_items(host) {
                    self.delay_timer = self.inventory_delay.get();
                    return;
                }
                if !shulker && self.search_shulkers.get() {
                    let empty = (0..36).find(|&i| inv::stack(host, i).is_none_or(|s| s.count() == 0));
                    if let (Some(to), Some(menu)) = (empty, inv::menu(host)) {
                        let from = (0..27).find(|&i| menu.slot(host, i).flatten().is_some_and(|s| self.useful_shulker(host, &s)));
                        if let (Some(from), Some(to)) = (from, inv::slot_id(host, to)) {
                            inv::move_ids(host, from, to);
                            self.delay_timer = self.inventory_delay.get();
                        }
                    }
                }
                host.close_screen();
                self.break_container = true;
            } else {
                if !search {
                    self.break_container = true;
                }
                self.handle_container_block(m, host, pos);
            }
        } else if is_air(&block) {
            if self.break_container {
                self.break_container = false;
                if self.indicate_stopping {
                    self.task = RestockTask::default();
                } else {
                    self.start_restock(m, host);
                }
                return;
            }
            self.place_slot(host, pos, slot, 0, true);
        } else {
            self.error(m, host, "Invalid block at container restocking position?");
        }
    }

    fn no_bow(&mut self, m: &Module, host: &mut dyn ClientHost) {
        self.destroy_crystal_traps.set(false);
        m.warning(host, "No bow found to destroy crystal traps with. Toggling the setting off.");
        self.set_state(m, host, State::Forward);
    }

    fn release_bow(&mut self) {
        interact::release_item();
        self.drawn = 0;
    }

    /// `BowItem.getPowerForTime`.
    fn power(ticks: i32) -> f32 {
        let f = ticks as f32 / 20.0;
        ((f * f + f * 2.0) / 3.0).min(1.0)
    }

    fn tick_crystals(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return;
        }
        let holding = id_of(host, &inv::main_hand(host)) == "minecraft:bow";
        if !holding {
            let slot = self.move_to_hotbar(m, host, &|_, host, s| inv::id_of(host, s.item()).as_deref() == Some("minecraft:bow"));
            if slot == -1 {
                self.release_bow();
                self.no_bow(m, host);
                return;
            }
            inv::swap(host, slot, false);
        }
        let existing = self.target.and_then(|id| interact::crystals().into_iter().find(|c| c.0 == id));
        let target = match existing {
            Some(t) => t,
            None => {
                let Some(&found) = self.trap_crystals(host).first() else {
                    self.release_bow();
                    self.set_state(m, host, State::Forward);
                    return;
                };
                self.target = Some(found.0);
                self.shots = 0;
                found
            }
        };
        if self.shots >= 3 {
            self.ignore_crystals.insert(target.0);
            m.warning(host, "Detected potential hangup on a crystal. Adding it to ignore list and continuing forward.");
            self.release_bow();
            self.set_state(m, host, State::Forward);
            return;
        }
        let at = target.1;
        let me = eye(host);
        let (x, y, z) = (at[0] - me[0], at[1] + 0.5 - me[1], at[2] - me[2]);
        let h = (x * x + z * z).sqrt();
        if let Some((yaw, straight)) = interact::angles_to_point(host, at) {
            let velocity = Self::power(self.drawn);
            let g = 0.006f32;
            let v2 = velocity * velocity;
            let root = f64::from(v2 * v2) - f64::from(g) * (f64::from(g) * h * h + 2.0 * y * f64::from(v2));
            let pitch = -((f64::from(v2) - root.sqrt()) / (f64::from(g) * h)).atan().to_degrees();
            self.set_view(host, yaw as f32, Some(if pitch.is_nan() { straight as f32 } else { pitch as f32 }));
        }
        if Self::power(self.drawn - 3) >= 1.0 {
            self.release_bow();
            self.cooldown = 20;
            self.shots += 1;
        } else {
            interact::hold_use(true);
            interact::use_item();
        }
    }
}

impl Behaviour for HighwayBuilder {
    fn on_activate(&mut self, m: &Module, host: &mut dyn ClientHost) {
        if host.local_player().is_none() || interact::motion().is_none() {
            self.dir = None;
            return;
        }
        self.input = Input::default();
        self.place_timer = 0;
        self.break_timer = 0;
        self.count = 0;
        self.ignore_crystals.clear();
        self.normal_mining = None;
        self.packet_mining = None;
        self.stopped = false;
        let d = Dir::get(host.local_rotation().map_or(0.0, |r| r[0]));
        self.dir = Some(d);
        self.left = d.rotate_left_skip_one();
        self.right = self.left.opposite();
        self.state = State::Forward;
        // `setState` runs before the position is taken, as there.
        self.start = position();
        self.set_state(m, host, State::Center);
        self.last_breaking = [0; 3];
        self.start = position();
        self.blocks_broken = 0;
        self.blocks_placed = 0;
        self.display_info = true;
        self.suspended = false;
        self.task = RestockTask::default();
        let rotation = self.rotation.get();
        if self.blocks_per_tick.get() > 1 && rotation.mine() {
            m.warning(host, "With rotations enabled, you can break at most 1 block per tick.");
        }
        if self.placements_per_tick.get() > 1 && rotation.place() {
            m.warning(host, "With rotations enabled, you can place at most 1 block per tick.");
        }
        let on = |name: &str| crate::modules::get(name).is_some_and(|m| m.is_active());
        if on("instant-rebreak") {
            m.warning(host, "It's recommended to disable the Instant Rebreak module and instead use the 'instantly-rebreak-echests' setting to avoid errors.");
        }
        if on("speed") && d.diagonal() {
            m.warning(host, "It's recommended to disable the Speed module to avoid misalignment on diagonals.");
        }
        if !on("velocity") {
            m.warning(host, "It's recommended to enable the Velocity module to avoid misalignment (entity pushing, liquid movement).");
        }
        if !self.warned && on("no-ghost-blocks") {
            m.info(host, "The No Ghost Blocks module is useful to prevent desyncs on laggy servers. However, it will also slow Highway Builder down, and comes with the risks of incorrect statistics and packet kicks.");
            self.warned = true;
        }
    }

    fn on_deactivate(&mut self, m: &Module, host: &mut dyn ClientHost) {
        crate::modules::render::break_indicators::set_highway_blocks(Vec::new());
        interact::hold_use(false);
        self.input = Input::default();
        if host.local_player().is_none() {
            return;
        }
        if let Some(d) = self.dir {
            self.set_view(host, d.yaw(), None);
        }
        if self.display_info {
            m.info(host, &format!("Distance: (highlight){:.0}", utils::squared_distance(position(), self.start).sqrt()));
            m.info(host, &format!("Blocks broken: (highlight){}", self.blocks_broken));
            m.info(host, &format!("Blocks placed: (highlight){}", self.blocks_placed));
        }
    }

    fn game_left(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.suspended = true;
        self.inventory = false;
        interact::contents_received(Some(-1));
    }

    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        self.tick_count += 1;
        if host.local_player().is_none() || interact::motion().is_none() || self.stopped {
            return;
        }
        position();
        if self.dir.is_none() {
            self.on_activate(m, host);
            return;
        }
        if self.suspended {
            if self.inventory || interact::contents_received(None) == 0 {
                self.on_resume();
            } else {
                return;
            }
        }
        if self.drawn >= 0 && interact::using_item() && self.state == State::DefuseCrystalTraps {
            self.drawn += 1;
        }
        if self.width.get() < 3 && self.dir.is_some_and(Dir::diagonal) {
            m.error(host, "Diagonal highways with width less than 3 are not supported.");
            self.display_info = false;
            self.stopped = true;
            m.queue_toggle();
            return;
        }
        // AutoEat, AutoGap and KillAura, which would pause this, are not ported yet.
        if self.pause_on_lag.get() && interact::since_last_tick() >= 1.5 {
            self.input = Input::default();
            return;
        }
        self.count = 0;
        if position()[1] < self.start[1] - 0.5 {
            self.set_state(m, host, State::ReLevel);
        }
        self.tick_double_mine(host);
        if !self.stopped {
            self.tick_state(m, host);
        }
        if self.break_timer > 0 {
            self.break_timer -= 1;
        }
        if self.place_timer > 0 {
            self.place_timer -= 1;
        }
    }

    fn movement_input(&mut self, _: &Module, _: &dyn ClientHost, event: &mut MovementInputEvent) {
        if self.dir.is_none() || self.suspended || self.stopped {
            return;
        }
        let i = &self.input;
        let axis = |a: bool, b: bool| f32::from(u8::from(a)) - f32::from(u8::from(b));
        event.forward = axis(i.forward, i.backward);
        event.strafe = axis(i.left, i.right);
        event.forward_key = i.forward;
        event.backward_key = i.backward;
        event.left_key = i.left;
        event.right_key = i.right;
        event.jump = i.jump;
        event.sneak = i.sneak;
        event.sprint = false;
    }

    fn render_2d(&mut self, _: &Module, host: &dyn ClientHost, draw: &mut dyn DrawContext) {
        if self.suspended || !self.render_mine.get() {
            return;
        }
        let Some(camera) = host.camera() else { return };
        let window = utils::window(host);
        let mut r = Renderer::new();
        for block in [&self.normal_mining, &self.packet_mining].into_iter().flatten() {
            let Some((at, scale)) = nametag::to_2d(&camera, window, center(block.pos), 2.0, false) else { continue };
            let letter = if block.packet { "P" } else { "N" };
            nametag::around(&mut r, at, scale, |r| {
                let text = crate::gui::font::Writer::begin(1.0);
                text.render(r, letter, -text.width(letter, false) / 2.0, 0.0, crate::renderer::rgba(255, 255, 255, 255), true);
            });
        }
        r.finish(draw, host, crate::gui::gui_scale(host));
    }

    fn render_3d(&mut self, _: &Module, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let mining = [&self.normal_mining, &self.packet_mining];
        crate::modules::render::break_indicators::set_highway_blocks(
            mining.into_iter().flatten().map(|b| (b.pos, self.progress(b))).collect(),
        );
        if self.suspended || self.dir.is_none() || host.local_player().is_none() {
            return;
        }
        let mut r = Renderer3D::default();
        let mut draw = |blocks: Vec<Pos>, good: &dyn Fn(Pos) -> bool, mine: bool| {
            let (side, line, mode) = if mine {
                (self.mine_side.get(), self.mine_line.get(), self.mine_shape.get())
            } else {
                (self.place_side_color.get(), self.place_line.get(), self.place_shape.get())
            };
            let shown: HashSet<Pos> = blocks.iter().copied().filter(|&p| good(p)).collect();
            for &p in blocks.iter().filter(|p| shown.contains(*p)) {
                let mut exclude = 0;
                for (d, bit) in [
                    ([0, -1, 0], dir::DOWN), ([0, 1, 0], dir::UP), ([0, 0, -1], dir::NORTH),
                    ([0, 0, 1], dir::SOUTH), ([-1, 0, 0], dir::WEST), ([1, 0, 0], dir::EAST),
                ] {
                    if shown.contains(&[p[0] + d[0], p[1] + d[1], p[2] + d[2]]) {
                        exclude |= bit;
                    }
                }
                let a = p.map(f64::from);
                r.boxed(a, [a[0] + 1.0, a[1] + 1.0, a[2] + 1.0], side, line, mode, exclude);
            }
        };
        if self.render_mine.get() {
            draw(self.front(), &|p| self.can_mine(host, p, true), true);
            if self.floor.get() == Floor::Replace {
                draw(self.floor_blocks(), &|p| self.can_mine(host, p, false), true);
            }
            if self.railings.get() {
                draw(self.railing_blocks(0), &|p| self.can_mine(host, p, false), true);
            }
            if self.mine_above_railings.get() {
                draw(self.railing_blocks(1), &|p| self.can_mine(host, p, true), true);
            }
            if self.state == State::MineEChestBlockade {
                draw(self.blockade(true, self.blockade_type.get()), &|p| self.can_mine(host, p, true), true);
            }
        }
        if self.render_place.get() {
            draw(self.liquids(), &|p| self.can_place(host, p, true), false);
            if self.railings.get() {
                draw(self.railing_blocks(0), &|p| self.can_place(host, p, false), false);
                if self.corner_block.get() {
                    let rails = self.railing_blocks(0);
                    draw(
                        self.railing_blocks(-1),
                        &|p| {
                            rails.iter().any(|&q| !self.wanted(&block_id(host, q)) && up(q, -1) == p)
                                && self.can_place(host, p, false)
                        },
                        false,
                    );
                }
            }
            draw(self.floor_blocks(), &|p| self.can_place(host, p, false), false);
            if self.state == State::PlaceEChestBlockade {
                draw(self.blockade(false, self.blockade_type.get()), &|p| self.can_place(host, p, false), false);
            }
        }
        r.flush(&mut *event.draw);
    }
}

impl HighwayBuilder {
    /// Back in a world with its inventory: carry on.
    fn on_resume(&mut self) {
        self.input = Input::default();
        self.place_timer = 0;
        self.break_timer = 0;
        self.count = 0;
        self.ignore_crystals.clear();
        self.normal_mining = None;
        self.packet_mining = None;
        self.suspended = false;
    }
}
