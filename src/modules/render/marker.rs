//! `systems.modules.render.marker`: Marker, its cuboid and 2D sphere.
use crate::gui::widget::{Container, HList, VList, dynamic};
use crate::gui::{Page, containers, controls, settings_ui};
use crate::module::{Behaviour, Category, Info, Module};
use crate::nbt::{Compound, Tag};
use crate::renderer::{Color, Renderer3D, ShapeMode, dir, rgba};
use crate::systems::waypoints::{Dimension, dimension};
use crate::settings::{Keybind, Setting, Settings, block_pos, boolean, color, int, keybind, string};
use mod_api::ClientHost;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

crate::meteor_enum!(
    enum CuboidMode { Full => "Full" }
);

const CUBOID: &str = "Cuboid";
const SPHERE: &str = "Sphere-2D";
/// The factory's names, in the order Java's `HashMap` gives them.
const TYPES: [&str; 2] = [SPHERE, CUBOID];

struct Cuboid {
    pos1: Setting<[i32; 3]>,
    pos2: Setting<[i32; 3]>,
    shape_mode: Setting<ShapeMode>,
    side: Setting<Color>,
    line: Setting<Color>,
}

struct Sphere {
    center: Setting<[i32; 3]>,
    radius: Setting<i32>,
    layer: Setting<i32>,
    limit: Setting<bool>,
    range: Setting<i32>,
    shape_mode: Setting<ShapeMode>,
    side: Setting<Color>,
    line: Setting<Color>,
    next: Setting<Keybind>,
    previous: Setting<Keybind>,
    /// The blocks of one layer and what each was computed from.
    blocks: RefCell<(Option<([i32; 3], i32, i32)>, Vec<([i32; 3], i32)>)>,
}

enum Shape {
    Cuboid(Cuboid),
    Sphere(Sphere),
}

struct Item {
    settings: Settings,
    name: Setting<String>,
    dimension: Setting<Dimension>,
    active: Setting<bool>,
    shape: Shape,
}

impl Item {
    fn create(kind: &str) -> Option<Item> {
        if kind != CUBOID && kind != SPHERE {
            return None;
        }
        let settings = Settings::default();
        let base = settings.group("Base");
        let name = base.add(string("name", "Custom name for this marker.", ""));
        base.add(string("description", "Custom description for this marker.", ""));
        let dimension = base.add(Dimension::setting("dimension", "In which dimension this marker should be visible.", Dimension::Overworld));
        let active = base.add(boolean("active", "Is this marker visible.", false));
        let general = settings.default_group();
        let shape = if kind == CUBOID {
            let pos1 = general.add(block_pos("pos-1", "1st corner of the cuboid", [0; 3]));
            let pos2 = general.add(block_pos("pos-2", "2nd corner of the cuboid", [0; 3]));
            let render = settings.group("Render");
            render.add(CuboidMode::setting("mode", "What mode to use for this marker.", CuboidMode::Full));
            let shape_mode = render.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both));
            let side = render.add(color("side-color", "The color of the sides of the blocks being rendered.", rgba(0, 100, 255, 50)));
            let line = render.add(color("line-color", "The color of the lines of the blocks being rendered.", rgba(0, 100, 255, 255)));
            Shape::Cuboid(Cuboid { pos1, pos2, shape_mode, side, line })
        } else {
            let center = general.add(block_pos("center", "Center of the sphere", [0; 3]));
            let radius = general.add(int("radius", "Radius of the sphere", 20).min(1).no_slider());
            let layer = general.add(int("layer", "Which layer to render", 0).min(0).no_slider());
            let render = settings.group("Render");
            let keys = settings.group("Keybinding");
            let limit = render.add(boolean("limit-render-range", "Whether to limit rendering range (useful in very large circles)", false));
            let l = limit.clone();
            let range = render.add(int("render-range", "Rendering range", 10).min(1).slider_min(1).slider_max(20).visible(move || l.get()));
            let shape_mode = render.add(ShapeMode::setting("shape-mode", "How the shapes are rendered.", ShapeMode::Both));
            let side = render.add(color("side-color", "The color of the sides of the blocks being rendered.", rgba(0, 100, 255, 50)));
            let line = render.add(color("line-color", "The color of the lines of the blocks being rendered.", rgba(0, 100, 255, 255)));
            let next = keys.add(keybind("next-layer-keybind", "Keybind to increment layer", Keybind::none()));
            let previous = keys.add(keybind("prev-layer-keybind", "Keybind to increment layer", Keybind::none()));
            Shape::Sphere(Sphere { center, radius, layer, limit, range, shape_mode, side, line, next, previous, blocks: RefCell::default() })
        };
        Some(Item { settings, name, dimension, active, shape })
    }

    fn kind(&self) -> &'static str {
        match self.shape {
            Shape::Cuboid(_) => CUBOID,
            Shape::Sphere(_) => SPHERE,
        }
    }

    fn visible(&self, host: &dyn ClientHost) -> bool {
        self.active.get() && self.dimension.get() == dimension(host)
    }
}

/// `calcCircle`: one horizontal layer of the sphere, with each block's hidden sides.
fn circle(center: [i32; 3], radius: i32, layer: i32) -> Vec<([i32; 3], i32)> {
    let r_sq = radius as i64 * radius as i64;
    let dy = -radius as i64 + layer as i64;
    let y = center[1] + dy as i32;
    let mut at: Vec<[i32; 2]> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut dx = 0i64;
    loop {
        // Java's `Math.round` of NaN is 0
        let dz = ((r_sq - (dx * dx + dy * dy)) as f64).sqrt();
        let dz = if dz.is_nan() { 0 } else { (dz + 0.5).floor() as i64 };
        let (x, z) = (dx as i32, dz as i32);
        for [a, b] in [[x, z], [z, x], [-x, -z], [-z, -x], [x, -z], [z, -x], [-x, z], [-z, x]] {
            let p = [center[0] + a, center[2] + b];
            if seen.insert(p) {
                at.push(p);
            }
        }
        if dx >= dz {
            break;
        }
        dx += 1;
    }
    at.iter()
        .map(|&[x, z]| {
            let mut exclude = 0;
            for (n, side) in [([x + 1, z], dir::EAST), ([x - 1, z], dir::WEST), ([x, z + 1], dir::SOUTH), ([x, z - 1], dir::NORTH)] {
                if seen.contains(&n) {
                    exclude |= side;
                }
            }
            ([x, y, z], exclude)
        })
        .collect()
}

#[derive(Default)]
struct List {
    items: Vec<Rc<Item>>,
    version: u64,
}

thread_local! {
    static MARKERS: RefCell<List> = RefCell::default();
}

fn items() -> Vec<Rc<Item>> {
    MARKERS.with_borrow(|m| m.items.clone())
}

fn change(f: impl FnOnce(&mut Vec<Rc<Item>>)) {
    MARKERS.with_borrow_mut(|m| {
        f(&mut m.items);
        m.version += 1;
    });
}

/// The layer keys (`KeybindSetting.action`), which work with the module on or off.
pub fn key(host: &dyn ClientHost, key: &str, modifiers: u32) {
    for item in items() {
        let Shape::Sphere(s) = &item.shape else { continue };
        if !item.visible(host) {
            continue;
        }
        if s.next.get().matches(key, modifiers) && s.layer.get() < s.radius.get() * 2 {
            s.layer.set(s.layer.get() + 1);
        }
        if s.previous.get().matches(key, modifiers) {
            s.layer.set(s.layer.get() - 1);
        }
    }
}

/// Java registers each marker's colours for rainbow with the module.
pub fn update_rainbow(rgb: [i32; 3]) {
    for item in items() {
        item.settings.update_rainbow(rgb);
    }
}

fn edit_screen(item: Rc<Item>) -> Page {
    let title = item.name.get();
    Page::Custom(Rc::new(move |th, win| {
        let mut view = containers::view(win[1] - th.s(128.0));
        view.only_when_over = false;
        view.add(settings_ui::settings_widget(th, &item.settings, win)).expand_x();
        let spec = containers::WindowSpec { title: &title, id: None, icon: None, lead: None, padding: 8.0, spacing: 3.0, win };
        let mut root = crate::gui::widget::Stack::default();
        root.add(containers::window(th, spec, view)).center_x();
        Box::new(root)
    }))
}

/// `fillList`.
fn fill_list(world: Dimension) -> VList {
    let mut list = VList::default();
    for item in items() {
        let mut row = HList::default();
        Container::add(&mut row, controls::label(item.name.get()));
        Container::add(&mut row, controls::label(format!(" - {}", item.dimension.get().text())).secondary()).expand_x();
        let (get, set) = (item.clone(), item.clone());
        Container::add(&mut row, controls::checkbox(move || get.active.get(), move |_, on| {
            set.active.set(on);
        }));
        let edit = item.clone();
        Container::add(
            &mut row,
            controls::icon_button("edit", "", move |cx, _| {
                let item = edit.clone();
                cx.later(move |host| crate::gui::open(host, edit_screen(item)));
            }),
        );
        let remove = item.clone();
        Container::add(&mut row, controls::minus(move |_, _| change(|items| items.retain(|i| !Rc::ptr_eq(i, &remove)))));
        Container::add(&mut list, row).expand_x();
    }
    let mut bottom = HList::default();
    let chosen = Rc::new(Cell::new(0usize));
    let (get, set) = (chosen.clone(), chosen.clone());
    Container::add(
        &mut bottom,
        controls::dropdown(TYPES.iter().map(|t| (*t).to_owned()).collect(), move || get.get(), move |_, i| set.set(i)),
    );
    Container::add(
        &mut bottom,
        controls::button("Add", move |_, _| {
            if let Some(item) = Item::create(TYPES[chosen.get()]) {
                item.name.set(TYPES[chosen.get()].to_owned());
                item.dimension.set(world);
                change(|items| items.push(Rc::new(item)));
            }
        }),
    )
    .expand_x();
    Container::add(&mut list, bottom).expand_x();
    list
}

struct Marker {
    /// Where the player is, for new markers.
    world: Rc<Cell<usize>>,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Render, "marker", "Renders shapes. Useful for large scale projects"),
        |_: &Settings| Marker { world: Rc::default() },
    );
}

impl Behaviour for Marker {
    fn save_extra(&self, t: &mut Compound) {
        let list = items()
            .iter()
            .map(|item| {
                let mut marker = Compound::new();
                marker.put("settings", Tag::Compound(item.settings.to_tag()));
                let mut entry = Compound::new();
                entry.put_str("type", item.kind());
                entry.put("marker", Tag::Compound(marker));
                Tag::Compound(entry)
            })
            .collect();
        t.put("markers", Tag::list(list));
    }

    fn load_extra(&mut self, t: &Compound) {
        let loaded = t
            .list("markers")
            .iter()
            .filter_map(Tag::as_compound)
            .filter_map(|entry| {
                let item = Item::create(&entry.str_or("type", ""))?;
                if let Some(settings) = entry.compound("marker").get("settings").and_then(Tag::as_compound) {
                    item.settings.from_tag(settings);
                }
                Some(Rc::new(item))
            })
            .collect();
        change(|items| *items = loaded);
    }

    fn render_3d(&mut self, _: &Module, host: &dyn ClientHost, event: &mut mod_api::SubmitCustomGeometryEvent<'_>) {
        let player = crate::utils::player_entity(host).and_then(|p| p.position(host));
        let mut r = Renderer3D::default();
        for item in items() {
            if !item.visible(host) {
                continue;
            }
            match &item.shape {
                Shape::Cuboid(c) => {
                    let (a, b) = (c.pos1.get(), c.pos2.get());
                    let low = std::array::from_fn(|i| a[i].min(b[i]) as f64);
                    let high = std::array::from_fn(|i| (a[i].max(b[i]) + 1) as f64);
                    r.boxed(low, high, c.side.get(), c.line.get(), c.shape_mode.get(), 0);
                }
                Shape::Sphere(s) => {
                    let from = (s.center.get(), s.radius.get(), s.layer.get());
                    let mut blocks = s.blocks.borrow_mut();
                    if blocks.0 != Some(from) {
                        *blocks = (Some(from), circle(from.0, from.1, from.2));
                    }
                    let reach = s.range.get() as f64;
                    for &(pos, exclude) in &blocks.1 {
                        let near = !s.limit.get()
                            || player.is_some_and(|p| crate::utils::squared_distance(p, pos.map(f64::from)) <= reach * reach);
                        if near {
                            r.block(pos, s.side.get(), s.line.get(), s.shape_mode.get(), exclude);
                        }
                    }
                }
            }
        }
        r.flush(&mut *event.draw);
    }

    fn widget(&self) -> Option<VList> {
        let world = self.world.clone();
        let mut list = VList::default();
        let key = || {
            let version = MARKERS.with_borrow(|m| m.version);
            let labels: Vec<String> = items().iter().map(|i| format!("{}/{}", i.name.get(), i.dimension.get().text())).collect();
            format!("{version} {labels:?}")
        };
        Container::add(
            &mut list,
            dynamic(key, move || {
                let at = [Dimension::Overworld, Dimension::Nether, Dimension::End][world.get()];
                Box::new(fill_list(at))
            }),
        )
        .expand_x();
        Some(list)
    }

    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        self.world.set(dimension(&*host) as usize);
    }
}
