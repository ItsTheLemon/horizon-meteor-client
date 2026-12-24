//! `systems.modules.render.WaypointsModule`.
use crate::gui::font::Writer;
use crate::gui::theme::Theme;
use crate::gui::widget::{Base, Container, Cx, Table, VList, Widget, dynamic};
use crate::gui::render::Renderer;
use crate::gui::{Page, containers, controls, nametag, settings_ui};
use crate::module::{Behaviour, Category, Info, Module};
use crate::renderer::{col, rgba};
use crate::settings::{Setting, Settings, boolean, int};
use crate::systems::waypoints::{self, Dimension, Icon, NearAction, Waypoint, dimension};
use crate::utils;
use mod_api::{ClientHost, DrawContext};
use std::cell::Cell;
use std::rc::Rc;

fn icon_texture(icon: Icon) -> String {
    format!("waypoint_{}", icon.text())
}

/// `WIcon`.
struct WaypointIcon {
    base: Base,
    waypoint: Rc<Waypoint>,
}

impl Widget for WaypointIcon {
    fn base(&self) -> &Base {
        &self.base
    }
    fn base_mut(&mut self) -> &mut Base {
        &mut self.base
    }
    fn size(&mut self, th: &Theme) {
        (self.base.w, self.base.h) = (th.s(32.0), th.s(32.0));
    }
    fn draw(&mut self, _: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        let b = &self.base;
        r.texture(&icon_texture(self.waypoint.icon.get()), b.x, b.y, b.w, b.w, col(self.waypoint.color.get()));
    }
}

/// What the screens need from the world, noted each tick.
#[derive(Clone, Copy, Default)]
struct Player {
    pos: [i32; 3],
    dimension: usize,
    operator: bool,
}

const DIMENSIONS: [Dimension; 3] = [Dimension::Overworld, Dimension::Nether, Dimension::End];

thread_local! {
    static PLAYER: Cell<Option<Player>> = const { Cell::new(None) };
}

/// Called every tick, with the module on or off: its screen works either way.
pub fn note_player(host: &dyn ClientHost) {
    let at = utils::player_entity(host).and_then(|p| p.position(host));
    PLAYER.set(at.map(|p| Player {
        pos: p.map(|v| v.floor() as i32),
        dimension: dimension(host) as usize,
        operator: crate::operator(),
    }));
}

pub fn forget_player() {
    PLAYER.set(None);
}

/// `EditWaypointScreen`.
fn edit_screen(value: Rc<Waypoint>, is_new: bool) -> Page {
    let title = if is_new { "New" } else { "Edit" };
    Page::Custom(Rc::new(move |th, win| {
        let mut view = containers::view(win[1] - th.s(128.0));
        view.only_when_over = false;
        view.add(settings_ui::settings_widget(th, &value.settings, win)).expand_x();
        view.add(controls::separator("")).expand_x();
        let value = value.clone();
        view.add(controls::button(if is_new { "Create" } else { "Save" }, move |cx, _| {
            if value.name.get().trim().is_empty() {
                return;
            }
            waypoints::add(value.clone());
            cx.later(|host| crate::gui::back(host));
        }))
        .expand_x();
        let spec = containers::WindowSpec { title, id: None, icon: None, lead: None, padding: 8.0, spacing: 3.0, win };
        let mut root = crate::gui::widget::Stack::default();
        root.add(containers::window(th, spec, view)).center_x();
        Box::new(root)
    }))
}

/// `initTable`.
fn table(player: Player) -> Table {
    let here = DIMENSIONS[player.dimension];
    let mut t = Table::default();
    for w in waypoints::all() {
        let valid = w.shown_in(here);
        t.add(WaypointIcon { base: Base::default(), waypoint: w.clone() });
        let name = controls::label(w.name.get());
        t.add(if valid { name } else { name.secondary() }).expand_cell_x();
        let (get, set) = (w.clone(), w.clone());
        t.add(controls::checkbox(move || get.visible.get(), move |_, on| {
            set.visible.set(on);
            waypoints::save();
        }));
        let edit = w.clone();
        t.add(controls::icon_button("edit", "", move |cx, _| {
            let w = edit.clone();
            cx.later(move |host| crate::gui::open(host, edit_screen(w, false)));
        }));
        if valid {
            let target = w.clone();
            t.add(controls::button("Goto", move |cx, _| {
                let w = target.clone();
                cx.later(move |host| {
                    if crate::pathing::is_pathing(host) {
                        crate::pathing::stop(host);
                    }
                    crate::pathing::move_to(host, w.pos_in(waypoints::dimension(&*host)), false);
                });
            }));
        }
        if player.operator {
            let target = w.clone();
            t.add(controls::button("TP", move |cx, _| {
                let [x, y, z] = target.pos.get();
                let level = match target.dimension.get() {
                    Dimension::Overworld => "minecraft:overworld",
                    Dimension::Nether => "minecraft:the_nether",
                    Dimension::End => "minecraft:the_end",
                };
                let command = format!("/execute in {level} run tp {x} {y} {z}");
                cx.later(move |host| {
                    let _ = host.send_chat(&command);
                });
            }));
        }
        let remove = w.clone();
        t.add(controls::confirmed_minus(move |_| waypoints::remove(&remove)));
        t.row();
    }
    t.add(controls::separator("")).expand_x();
    t.row();
    t.add(controls::button("Create", move |cx, _| {
        let w = Waypoint::default();
        w.name.set(String::new());
        w.pos.set([player.pos[0], player.pos[1] + 2, player.pos[2]]);
        w.dimension.set(here);
        let w = Rc::new(w);
        cx.later(move |host| crate::gui::open(host, edit_screen(w, true)));
    }))
    .expand_x();
    t
}

/// `cleanDeathWPs`: only the first `max` death waypoints stay.
fn clean_deaths(max: i32) {
    let extra: Vec<*const Waypoint> = waypoints::all()
        .iter()
        .filter(|w| w.name.get().starts_with("Death ") && w.icon.get() == Icon::Skull)
        .skip(max.max(0) as usize)
        .map(Rc::as_ptr)
        .collect();
    if !extra.is_empty() {
        waypoints::remove_if(|w| extra.contains(&(w as *const Waypoint)));
    }
}

thread_local! {
    /// `max-death-waypoints` and `chat`: `addDeath` works with the module off too.
    static DEATHS: std::cell::RefCell<Option<(Setting<i32>, Setting<bool>)>> = const { std::cell::RefCell::new(None) };
}

/// `WaypointsModule.addDeath`.
pub fn add_death(host: &mut dyn ClientHost, at: [f64; 3], here: crate::systems::waypoints::Dimension, time: &str) {
    let Some((max_deaths, death_chat)) = DEATHS.with_borrow(Clone::clone) else { return };
    if death_chat.get() {
        let message = format!("Died at §f§n{:.0}, {:.0}, {:.0}§r§7 on {time}.", at[0], at[1], at[2]);
        crate::chat::info_prefix(host, "Waypoints", &message);
    }
    if max_deaths.get() > 0 {
        let w = Waypoint::default();
        w.name.set(format!("Death {time}"));
        w.icon.set(Icon::Skull);
        let block = at.map(|v| v.floor() as i32);
        w.pos.set([block[0], block[1] + 2, block[2]]);
        w.dimension.set(here);
        w.near.set(NearAction::Delete);
        w.near_distance.set(4);
        waypoints::add(Rc::new(w));
    }
    clean_deaths(max_deaths.get());
}

/// `SimpleDateFormat("HH:mm:ss")`, in local time.
pub fn clock() -> String {
    let t = crate::utils::local_time();
    format!("{:02}:{:02}:{:02}", t.hour, t.minute, t.second)
}

struct Waypoints {
    text_distance: Setting<i32>,
    fade_distance: Setting<i32>,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Render, "waypoints", "Allows you to create waypoints."), Waypoints::new);
}

impl Waypoints {
    fn new(settings: &Settings) -> Waypoints {
        let general = settings.default_group();
        let death = settings.group("Death Position");
        let text_distance = general.add(
            int("text-render-distance", "Maximum distance from the center of the screen at which text will be rendered.", 100)
                .min(0)
                .slider_max(200),
        );
        let fade_distance = general.add(
            int("waypoint-fade-distance", "The distance to a waypoint at which it begins to start fading.", 20)
                .slider_min(0)
                .slider_max(100)
                .min(0),
        );
        let max_deaths = death.add(
            int("max-death-positions", "The amount of death positions to save, 0 to disable", 0)
                .min(0)
                .slider_max(20)
                .on_changed(|max| clean_deaths(*max)),
        );
        let death_chat = death.add(boolean("chat", "Send a chat message with your position once you die", false));
        DEATHS.set(Some((max_deaths, death_chat)));
        Waypoints { text_distance, fade_distance }
    }
}

impl Behaviour for Waypoints {
    fn screen_opened(&mut self, _: &Module, host: &mut dyn ClientHost, id: &str) {
        if !(id == "dead" || id.ends_with(":dead")) {
            return;
        }
        let Some(at) = utils::player_entity(&*host).and_then(|p| p.position(&*host)) else { return };
        let here = dimension(&*host);
        add_death(host, at, here, &clock());
    }

    fn render_2d(&mut self, _: &Module, host: &dyn ClientHost, draw: &mut dyn DrawContext) {
        let Some(camera) = host.camera() else { return };
        let window = utils::window(host);
        let center = [window[0] / 2.0, window[1] / 2.0];
        let here = dimension(host);
        let alive = utils::player_entity(host).is_some_and(|p| crate::mobs::health(host, p).is_none_or(|h| h > 0.0));
        let mut r = Renderer::new();
        let mut arrived = Vec::new();
        for w in waypoints::all() {
            if !w.visible.get() || !w.shown_in(here) {
                continue;
            }
            let block = w.pos_in(here);
            let pos = [block[0] as f64 + 0.5, block[1] as f64, block[2] as f64 + 0.5];
            let distance = utils::squared_distance(camera.position, pos).sqrt();
            if alive && w.near_enough(distance.floor() as i32) {
                match w.near.get() {
                    NearAction::Hide => {
                        w.visible.set(false);
                    }
                    NearAction::Delete => {
                        arrived.push(w.clone());
                        continue;
                    }
                    NearAction::Disabled => {}
                }
            }
            if distance > w.max_visible.get() as f64 {
                continue;
            }
            let Some((at, scale)) = nametag::to_2d(&camera, window, pos, w.scale.get() - 0.2, true) else { continue };
            let off_center = (at[0] - center[0]).hypot(at[1] - center[1]);
            let fade = self.fade_distance.get() as f64;
            let mut a = 1.0;
            if distance < fade {
                a = (distance - fade / 2.0) / (fade / 2.0);
                if a < 0.01 {
                    continue;
                }
            }
            let mut color = w.color.get();
            color.a = (color.a as f64 * a) as i32 as _;
            let icon = icon_texture(w.icon.get());
            let name = w.name.get();
            let near_center = off_center <= self.text_distance.get() as f64;
            nametag::around(&mut r, at, scale, |r| {
                r.texture(&icon, -16.0, -16.0, 32.0, 32.0, col(color));
                if near_center {
                    let white = rgba(255, 255, 255, (255.0 * a) as i32);
                    let text = Writer::begin(1.0);
                    text.render(r, &name, -text.width(&name, false) / 2.0, -16.0 - text.height(false), white, true);
                    let far = format!("{} blocks", distance.round() as i64);
                    text.render(r, &far, -text.width(&far, false) / 2.0, 16.0, white, true);
                }
            });
        }
        r.finish(draw, host, crate::gui::gui_scale(host));
        for w in arrived {
            waypoints::remove(&w);
        }
    }

    fn widget(&self) -> Option<VList> {
        let mut list = VList::default();
        crate::gui::widget::Container::add(
            &mut list,
            dynamic(
                || format!("{} {:?}", waypoints::version(), PLAYER.get().map(|p| (p.dimension, p.operator))),
                || match PLAYER.get() {
                    Some(player) => Box::new(table(player)),
                    None => Box::new(controls::label("You need to be in a world.")),
                },
            ),
        )
        .expand_x();
        Some(list)
    }
}
