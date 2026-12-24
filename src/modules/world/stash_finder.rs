//! `systems.modules.world.StashFinder`.
use crate::gui::widget::{Container, Table, VList, dynamic};
use crate::gui::{Page, containers, controls};
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{Color, Renderer3D, rgba};
use crate::settings::{Keybind, ListOf, Setting, Settings, boolean, color, int, keybind, list};
use mod_api::{ClientHost, Text};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

crate::meteor_enum!(
    enum Mode { Chat => "Chat", Toast => "Toast", Both => "Both" }
);

/// Java's default blacklist: the support blocks of trial chambers.
const BLACKLIST: &[&str] = &[
    "minecraft:oxidized_copper", "minecraft:oxidized_cut_copper", "minecraft:tuff_bricks", "minecraft:waxed_copper_block",
    "minecraft:waxed_oxidized_copper", "minecraft:waxed_oxidized_cut_copper", "minecraft:barrel", "minecraft:waxed_copper_bulb",
];

/// The CSV and JSON columns after `x` and `z`.
const FIELDS: [&str; 7] = ["chests", "barrels", "shulkers", "enderChests", "furnaces", "dispensersDroppers", "hoppers"];

#[derive(Clone, Copy, PartialEq)]
struct Chunk {
    pos: [i32; 2],
    counts: [i32; 7],
}

impl Chunk {
    fn total(&self) -> i32 {
        self.counts.iter().sum()
    }
    /// The middle block of the chunk.
    fn middle(&self) -> [i32; 2] {
        self.pos.map(|c| c * 16 + 7)
    }
}

#[derive(Default)]
struct Data {
    chunks: Vec<Chunk>,
    /// Traced chunks and the block their line points at (x, z).
    tracers: Vec<([i32; 2], [f64; 2])>,
    /// The stash file's world, as last resolved.
    world: String,
    /// Bumped on every change, so the widget builds again.
    version: u64,
}

fn folder(world: &str) -> PathBuf {
    PathBuf::from(crate::systems::FOLDER).join("stashes").join(world)
}

fn trace(data: &mut Data, chunk: Chunk) {
    let [x, z] = chunk.middle();
    let end = [x as f64, z as f64];
    data.tracers.retain(|t| t.0 != chunk.pos);
    data.tracers.push((chunk.pos, end));
}

/// `saveJson` (as Gson's pretty printer writes it) and `saveCsv`.
fn save(data: &Data) {
    let dir = folder(&data.world);
    let entries: Vec<String> = data
        .chunks
        .iter()
        .map(|c| {
            let counts: Vec<String> = FIELDS.iter().zip(c.counts).map(|(n, v)| format!("    \"{n}\": {v}")).collect();
            format!("  {{\n    \"chunkPos\": {{\n      \"x\": {},\n      \"z\": {}\n    }},\n{}\n  }}", c.pos[0], c.pos[1], counts.join(",\n"))
        })
        .collect();
    let json = if entries.is_empty() { "[]".to_owned() } else { format!("[\n{}\n]", entries.join(",\n")) };
    let mut csv = format!("x,z,{}\n", FIELDS.join(","));
    for c in &data.chunks {
        let counts: Vec<String> = c.counts.iter().map(i32::to_string).collect();
        csv.push_str(&format!("{},{},{}\n", c.pos[0], c.pos[1], counts.join(",")));
    }
    let result = std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(dir.join("stashes.json"), json))
        .and_then(|()| std::fs::write(dir.join("stashes.csv"), csv));
    if let Err(e) = result {
        eprintln!("[meteor-client] Error while writing the stash list: {e}");
    }
}

fn parse_json(text: &str) -> Option<Vec<Chunk>> {
    let text = text.trim();
    let inner = text.strip_prefix('[')?.strip_suffix(']')?;
    let mut out: Vec<Chunk> = Vec::new();
    // every `"name": number` pair in order; an "x" starts the next chunk
    for part in inner.split(',') {
        let Some((key, value)) = part.rsplit_once(':') else { continue };
        let key = key.trim().rsplit('"').nth(1)?;
        let value: i32 = value.trim().trim_end_matches(['}', ' ', '\n', '\r']).trim().parse().ok()?;
        // files a 1.21 build wrote carry the game's internal names for `x` and `z`
        let key = match key {
            "field_9181" => "x",
            "field_9180" => "z",
            other => other,
        };
        if key == "x" {
            out.push(Chunk { pos: [value, 0], counts: [0; 7] });
            continue;
        }
        let chunk = out.last_mut()?;
        if key == "z" {
            chunk.pos[1] = value;
        } else if let Some(i) = FIELDS.iter().position(|f| *f == key) {
            chunk.counts[i] = value;
        }
    }
    Some(out)
}

fn parse_csv(text: &str) -> Option<Vec<Chunk>> {
    text.lines()
        .skip(1)
        .map(|line| {
            let v: Vec<i32> = line.split(',').filter(|s| !s.is_empty()).map(|s| s.parse().ok()).collect::<Option<_>>()?;
            (v.len() == 9).then(|| Chunk { pos: [v[0], v[1]], counts: std::array::from_fn(|i| v[i + 2]) })
        })
        .collect()
}

struct StashFinder {
    storage: Setting<Vec<String>>,
    minimum_count: Setting<i32>,
    blacklist: Setting<Vec<String>>,
    minimum_distance: Setting<i32>,
    notifications: Setting<bool>,
    notification_mode: Setting<Mode>,
    render_tracer: Setting<bool>,
    tracer_color: Setting<Color>,
    arrival_distance: Setting<i32>,
    max_distance: Setting<i32>,
    render_column: Setting<bool>,
    column_color: Setting<Color>,
    clear_bind: Setting<Keybind>,
    data: Rc<RefCell<Data>>,
    pending: Vec<Chunk>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::World, "stash-finder", "Searches loaded chunks for storage blocks. Saves to <your minecraft folder>/meteor-client"),
        StashFinder::new,
    );
}

impl StashFinder {
    fn new(settings: &Settings) -> StashFinder {
        let general = settings.default_group();
        let render = settings.group("Render");
        let storage = general.add(list(ListOf::BlockEntityType, "storage-blocks", "Select the storage blocks to search for.", crate::modules::render::storage_esp::STORAGE));
        let minimum_count = general.add(
            int("minimum-storage-count", "The minimum amount of storage blocks in a chunk to record the chunk.", 4).min(1).slider_min(1),
        );
        let blacklist = general.add(list(
            ListOf::Block,
            "blacklisted-support-blocks",
            "Blocks that prevent counting a storage block entity when it sits on them.",
            BLACKLIST,
        ));
        let minimum_distance = general.add(
            int("minimum-distance", "The minimum distance you must be from spawn to record a certain chunk.", 0).min(0).slider_max(10000),
        );
        let notifications = general.add(boolean("notifications", "Sends Minecraft notifications when new stashes are found.", true));
        let n = notifications.clone();
        let notification_mode = general.add(
            Mode::setting("notification-mode", "The mode to use for notifications.", Mode::Both).visible(move || n.get()),
        );
        let render_tracer = render.add(boolean("render-tracer", "Renders a tracer to the last found stash.", true));
        let t = render_tracer.clone();
        let tracer_color = render.add(color("tracer-color", "Color of the stash tracer.", rgba(255, 215, 0, 255)).visible(move || t.get()));
        let t = render_tracer.clone();
        let arrival_distance = render.add(
            int("tracer-hide-at-distance", "Hide the trace when you are this close to the stash.", 16)
                .min(1)
                .slider_min(1)
                .slider_max(50)
                .visible(move || t.get()),
        );
        let t = render_tracer.clone();
        let max_distance = render.add(
            int("tracer-max-distance", "Hide the trace when you are farther than this distance from the stash.", 2000)
                .min(10)
                .slider_min(50)
                .slider_max(10000)
                .visible(move || t.get()),
        );
        let render_column = render.add(boolean("render-chunk-column", "Renders a vertical column at the center of traced chunks.", false));
        let c = render_column.clone();
        let column_color = render.add(color("chunk-column-color", "Color of the stash tracer column.", rgba(255, 215, 0, 100)).visible(move || c.get()));
        let clear_bind = render.add(keybind("clear-traces-bind", "Keybind to clear all stash traces.", Keybind::none()));
        StashFinder {
            storage,
            minimum_count,
            blacklist,
            minimum_distance,
            notifications,
            notification_mode,
            render_tracer,
            tracer_color,
            arrival_distance,
            max_distance,
            render_column,
            column_color,
            clear_bind,
            data: Rc::default(),
            pending: Vec::new(),
        }
    }

    /// Java loads on activating, which joining a world repeats. The join hook here runs
    /// before the world has a name, so the load waits for the first tick or chunk that has one.
    fn sync(&self, host: &dyn ClientHost) {
        let world = crate::utils::file_world_name(host);
        if !world.is_empty() && world != self.data.borrow().world {
            self.load(world);
        }
    }

    fn load(&self, world: String) {
        let mut data = self.data.borrow_mut();
        data.world = world;
        let dir = folder(&data.world);
        let json = std::fs::read_to_string(dir.join("stashes.json")).ok().and_then(|t| parse_json(&t));
        let chunks = json.or_else(|| std::fs::read_to_string(dir.join("stashes.csv")).ok().and_then(|t| parse_csv(&t)));
        if let Some(chunks) = chunks {
            data.chunks = chunks;
            data.version += 1;
        }
    }

    fn count(&self, host: &dyn ClientHost, pos: [i32; 2]) -> Option<Chunk> {
        let level = host.client_session().client_level()?;
        let (min_y, height) = level.height(host)?;
        let min = [pos[0] * 16, min_y, pos[1] * 16];
        let max = [min[0] + 16, min_y + height, min[2] + 16];
        let blacklisted: Vec<_> = self.blacklist.with(|l| l.iter().filter_map(|id| host.block_key(id)).collect());
        let mut chunk = Chunk { pos, counts: [0; 7] };
        for be in level.block_entities(host, min, max).unwrap_or_default() {
            if !self.storage.with(|l| l.iter().any(|k| *k == be.id)) {
                continue;
            }
            let below = [be.pos[0], be.pos[1] - 1, be.pos[2]];
            if level.block_state(host, below).is_some_and(|s| blacklisted.contains(&s.block())) {
                continue;
            }
            let id = be.id.strip_prefix("minecraft:").unwrap_or(&be.id);
            let field = match id {
                "chest" | "trapped_chest" => 0,
                "barrel" => 1,
                "shulker_box" => 2,
                "ender_chest" => 3,
                "furnace" | "blast_furnace" | "smoker" => 4,
                "dispenser" | "dropper" => 5,
                "hopper" => 6,
                _ => continue,
            };
            chunk.counts[field] += 1;
        }
        Some(chunk)
    }

    fn notify(&self, host: &mut dyn ClientHost, chunk: Chunk) {
        let mode = self.notification_mode.get();
        if mode != Mode::Toast {
            let [x, z] = chunk.middle();
            let mut style = mod_api::text::TextStyle::default();
            style.color = Some("white".to_owned());
            style.underlined = Some(true);
            style.hover = crate::commands::systems::hover(Text::literal("Path to stash"));
            style.click = Some(crate::chat::run_click(move |host| goto(host, chunk)));
            let gray = |text: &str| crate::chat::styled(text, "gray");
            let message = gray("Found stash at ")
                .append(gray("["))
                .append(Text::literal(format!("{x}, {z}")).with_style(style))
                .append(gray("]"))
                .append(gray("."));
            crate::chat::send_text(host, "", None, message);
        }
        if mode != Mode::Chat {
            let toast = mod_api::ModToast::new(Text::literal("Stash Finder")).description(Text::literal("Found Stash!"));
            let _ = host.add_toast(toast);
        }
    }
}

/// `PathManagers.get().moveTo(middle of the chunk, true)`.
fn goto(host: &dyn ClientHost, chunk: Chunk) {
    let [x, z] = chunk.middle();
    crate::pathing::move_to(host, [x, 0, z], true);
}

/// `ChunkScreen`.
fn chunk_screen(chunk: Chunk) -> Page {
    let [x, z] = chunk.middle();
    let title = format!("Chunk at {x}, {z}");
    Page::Custom(Rc::new(move |th, win| {
        let mut table = Table::default();
        table.add(controls::label("Total:"));
        table.add(controls::label(chunk.total().to_string()));
        table.row();
        table.add(controls::separator("")).expand_x();
        table.row();
        let names = ["Chests:", "Barrels:", "Shulkers:", "Ender Chests:", "Furnaces:", "Dispensers and droppers:", "Hoppers:"];
        for (name, count) in names.iter().zip(chunk.counts) {
            table.add(controls::label(*name));
            table.add(controls::label(count.to_string()));
            table.row();
        }
        let mut view = containers::view(win[1] - th.s(128.0));
        view.only_when_over = false;
        view.add(table).expand_x();
        let spec = containers::WindowSpec { title: &title, id: None, icon: None, lead: None, padding: 8.0, spacing: 3.0, win };
        let mut root = crate::gui::widget::Stack::default();
        root.add(containers::window(th, spec, view)).center_x();
        Box::new(root)
    }))
}

/// `fillTable`.
fn fill_table(shared: &Rc<RefCell<Data>>) -> Table {
    let mut table = Table::default();
    let chunks = shared.borrow().chunks.clone();
    for chunk in chunks {
        let [x, z] = chunk.middle();
        table.add(controls::label(format!("Pos: {x}, {z}"))).pad_right(10.0);
        table.add(controls::label(format!("Total: {}", chunk.total()))).pad_right(10.0);
        let (get, set) = (shared.clone(), shared.clone());
        table.add(controls::checkbox(
            move || get.borrow().tracers.iter().any(|t| t.0 == chunk.pos),
            move |_, checked| {
                let mut data = set.borrow_mut();
                if checked {
                    trace(&mut data, chunk);
                } else {
                    data.tracers.retain(|t| t.0 != chunk.pos);
                }
            },
        ));
        table.add(controls::button("Open", move |cx, _| cx.later(move |host| crate::gui::open(host, chunk_screen(chunk)))));
        table.add(controls::button("Goto", move |cx, _| cx.later(move |host| goto(host, chunk))));
        let data = shared.clone();
        table.add(controls::minus(move |_, _| {
            let mut data = data.borrow_mut();
            data.chunks.retain(|c| c.pos != chunk.pos);
            data.tracers.retain(|t| t.0 != chunk.pos);
            data.version += 1;
            save(&data);
        }));
        table.row();
    }
    table
}

impl Behaviour for StashFinder {
    fn on_activate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        // empty outside a world, and then `sync` loads
        self.data.borrow_mut().world = String::new();
        self.sync(&*host);
    }

    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        for chunk in std::mem::take(&mut self.pending) {
            self.notify(host, chunk);
        }
        self.sync(&*host);
        let mut data = self.data.borrow_mut();
        let bind = self.clear_bind.get();
        if bind.is_set() && crate::utils::key_down(&bind.key) {
            data.tracers.clear();
        }
    }

    fn chunk_load(&mut self, _: &Module, host: &dyn ClientHost, pos: [i32; 2]) {
        let (x, z) = ((pos[0] * 16).abs() as f64, (pos[1] * 16).abs() as f64);
        if x.hypot(z) < self.minimum_distance.get() as f64 {
            return;
        }
        let Some(chunk) = self.count(host, pos) else { return };
        if chunk.total() < self.minimum_count.get() {
            return;
        }
        self.sync(host);
        let previous = {
            let mut data = self.data.borrow_mut();
            let previous = match data.chunks.iter_mut().find(|c| c.pos == pos) {
                Some(old) => Some(std::mem::replace(old, chunk)),
                None => {
                    data.chunks.push(chunk);
                    None
                }
            };
            if self.render_tracer.get() {
                trace(&mut data, chunk);
            }
            data.version += 1;
            save(&data);
            previous
        };
        if self.notifications.get() && previous != Some(chunk) {
            // told from the next tick, which may write to the chat
            self.pending.push(chunk);
        }
    }

    fn render_3d(&mut self, _: &Module, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let mut data = self.data.borrow_mut();
        if data.tracers.is_empty() {
            return;
        }
        let Some(player) = crate::utils::player_entity(host) else { return };
        let (Some(at), Some(eye)) = (player.position(host), player.eye_position(host)) else { return };
        // arrived stashes lose their trace
        let arrival = self.arrival_distance.get() as f64;
        data.tracers.retain(|(_, end)| (end[0] - at[0]).hypot(end[1] - at[2]) > arrival);
        if !self.render_tracer.get() && !self.render_column.get() {
            return;
        }
        let Some(level) = host.client_session().client_level() else { return };
        let Some((bottom, height)) = level.height(host) else { return };
        let mut r = Renderer3D::default();
        for (_, end) in &data.tracers {
            if (end[0] - at[0]).hypot(end[1] - at[2]) > self.max_distance.get() as f64 {
                continue;
            }
            if self.render_tracer.get() {
                let center = crate::utils::screen_center(host, event.view);
                r.line(center, [end[0], eye[1], end[1]], self.tracer_color.get());
            }
            if self.render_column.get() {
                let (x1, x2, z1, z2) = (end[0] - 0.5, end[0] + 0.5, end[1] - 0.5, end[1] + 0.5);
                let (y1, y2) = (bottom as f64, (bottom + height) as f64);
                for (x, z) in [(x1, z1), (x1, z2), (x2, z1), (x2, z2)] {
                    r.line([x, y1, z], [x, y2, z], self.column_color.get());
                }
            }
        }
        r.flush(&mut *event.draw);
    }

    fn widget(&self) -> Option<VList> {
        let mut list = VList::default();
        let mut row = crate::gui::widget::HList::default();
        let data = self.data.clone();
        Container::add(
            &mut row,
            controls::button("Clear Chunks", move |_, _| {
                let mut data = data.borrow_mut();
                data.chunks.clear();
                data.tracers.clear();
                data.version += 1;
            }),
        );
        let data = self.data.clone();
        Container::add(
            &mut row,
            controls::button("Reset Tracers", move |_, _| {
                let mut data = data.borrow_mut();
                data.tracers.clear();
                data.version += 1;
            }),
        );
        Container::add(&mut list, row);
        let (key, build) = (self.data.clone(), self.data.clone());
        // `getWidget` sorts by total
        self.data.borrow_mut().chunks.sort_by_key(|c| -c.total());
        Container::add(&mut list, dynamic(move || key.borrow().version.to_string(), move || Box::new(fill_table(&build))));
        Some(list)
    }

    fn info_string(&self) -> Option<String> {
        Some(self.data.borrow().chunks.len().to_string())
    }
}
