//! `gui.screens` and `gui.tabs`: the Modules screen, a module's screen and the tab screens.
use super::containers::{self, Window, WindowSpec};
use super::controls::{self, *};
use super::render::Renderer;
use super::settings_ui::{self, settings_widget};
use super::textbox::{text_box, TextBox};
use super::theme::{AlignmentX, Theme};
use super::widget::*;
use super::multiplayer::System;
use super::{Page, tabs};
use crate::module::{Category, Module};
use crate::nbt::{Compound, Tag};
use mod_api::ClientHost;
use std::cell::RefCell;
use std::rc::Rc;

/// The tabs of `Tabs` whose systems this port has.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Modules,
    Config,
    Gui,
    Hud,
    Friends,
    Macros,
    Profiles,
    /// `PathManagerTab`, only with a path manager that has settings.
    PathManager,
}

impl Tab {
    const ALL: [Tab; 8] =
        [Tab::Modules, Tab::Config, Tab::Gui, Tab::Hud, Tab::Friends, Tab::Macros, Tab::Profiles, Tab::PathManager];
    pub fn all() -> &'static [Tab] {
        &Self::ALL[..if crate::pathing::AVAILABLE { 8 } else { 7 }]
    }
    pub fn name(self) -> &'static str {
        match self {
            Tab::Modules => "Modules",
            Tab::Config => "Config",
            Tab::Gui => "GUI",
            Tab::Hud => "HUD",
            Tab::Friends => "Friends",
            Tab::Macros => "Macros",
            Tab::Profiles => "Profiles",
            Tab::PathManager => "Baritone",
        }
    }
}

thread_local! {
    /// What is typed in the search window; new with each opening of the GUI.
    static SEARCH: RefCell<String> = RefCell::default();
}

pub fn clear_search() {
    SEARCH.with_borrow_mut(String::clear);
}

pub fn build(th: &Theme, page: &Page, win: [f64; 2]) -> Box<dyn Widget> {
    match page {
        Page::Tab(tab) => tab_screen(th, *tab, win),
        Page::Module(m) => module_screen(th, m, win),
        Page::HudEditor(e) => Box::new(super::hud_screens::editor(e, win)),
        Page::HudScreen(f, _) | Page::Custom(f) | Page::Stays(f) | Page::Locked(_, f) | Page::Copied(_, f) | Page::System(_, f) => f(th, win),
    }
}

// ---------------------------------------------------------------- top bar

struct TopButton {
    base: Base,
    tab: Tab,
    current: bool,
    pressed: bool,
}

impl Widget for TopButton {
    base_impl!();
    fn size(&mut self, th: &Theme) {
        self.base.w = th.pad() + th.text_width(self.tab.name(), false) + th.pad();
        self.base.h = th.pad() + th.text_height(false) + th.pad();
    }
    fn on_pressed(&mut self, _: &mut Cx, e: &Ev, used: bool) -> bool {
        if self.base.mouse_over && (e.button == 0 || e.button == 1) && !used {
            self.pressed = true;
        }
        self.pressed
    }
    fn on_released(&mut self, cx: &mut Cx, _: &Ev) -> bool {
        if std::mem::take(&mut self.pressed) && !self.current {
            let tab = self.tab;
            cx.later(move |host| super::open(host, Page::Tab(tab)));
        }
        false
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        let th = cx.th.clone();
        let b = &self.base;
        let c = th.background.get(self.pressed || self.current, b.mouse_over);
        match self.tab {
            _ if Some(&self.tab) == Tab::all().last() => r.rounded_side(b.x, b.y, b.w, b.h, c, th.round(), true),
            Tab::Modules => r.rounded_side(b.x, b.y, b.w, b.h, c, th.round(), false),
            _ => r.quad(b.x, b.y, b.w, b.h, c),
        }
        r.text(&th, self.tab.name(), b.x + th.pad(), b.y + th.pad(), th.text.get(), false);
    }
}

fn top_bar(current: Tab) -> HList {
    let mut bar = HList { spacing: 0.0, ..HList::default() };
    for &tab in Tab::all() {
        bar.add(TopButton { base: Base::default(), tab, current: tab == current, pressed: false });
    }
    bar
}

// ---------------------------------------------------------------- module button

/// `WMeteorModule`.
struct ModuleButton {
    base: Base,
    module: Rc<Module>,
    title: String,
    anim1: f64,
    anim2: f64,
    pressed: bool,
}

fn module_button(module: &Rc<Module>, title: Option<String>) -> ModuleButton {
    let on = if module.is_active() { 1.0 } else { 0.0 };
    let mut base = Base::default();
    base.tooltip = Some(module.info.description.to_owned());
    ModuleButton { base, module: module.clone(), title: title.unwrap_or_else(|| module.title.clone()), anim1: on, anim2: on, pressed: false }
}

impl Widget for ModuleButton {
    base_impl!();
    fn size(&mut self, th: &Theme) {
        let pad = th.s(4.0);
        self.base.w = pad + th.text_width(&self.title, false) + pad;
        self.base.h = pad + th.text_height(false) + pad;
    }
    fn on_pressed(&mut self, _: &mut Cx, e: &Ev, used: bool) -> bool {
        if self.base.mouse_over && (e.button == 0 || e.button == 1) && !used {
            self.pressed = true;
        }
        self.pressed
    }
    fn on_released(&mut self, cx: &mut Cx, e: &Ev) -> bool {
        if std::mem::take(&mut self.pressed) {
            let m = self.module.clone();
            if e.button == 0 {
                cx.later(move |host| crate::modules::toggle(&m, host));
            } else {
                cx.later(move |host| super::open(host, Page::Module(m)));
            }
        }
        false
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, _: [f64; 2], delta: f64) {
        let th = cx.th.clone();
        let (pad, active) = (th.s(4.0), self.module.is_active());
        let step = |v: f64, up: bool, by: f64| (v + if up { by } else { -by }).clamp(0.0, 1.0);
        self.anim1 = step(self.anim1, active || self.base.mouse_over, delta * 4.0);
        self.anim2 = step(self.anim2, active, delta * 6.0);
        let b = &self.base;
        if self.anim1 > 0.0 {
            r.quad(b.x, b.y, b.w * self.anim1, b.h, th.module_background.get());
        }
        if self.anim2 > 0.0 {
            r.quad(b.x, b.y + b.h * (1.0 - self.anim2), th.s(2.0), b.h * self.anim2, th.accent.get());
        }
        let tw = th.text_width(&self.title, false);
        let x = match th.module_alignment.get() {
            AlignmentX::Center => b.x + b.w / 2.0 - tw / 2.0,
            AlignmentX::Left => b.x + pad,
            AlignmentX::Right => b.x + b.w - pad - tw,
        };
        r.text(&th, &self.title, x, b.y + pad, th.text.get(), false);
    }
}

// ---------------------------------------------------------------- modules screen

fn category_icon(th: &Theme, id: &'static str) -> Option<&'static str> {
    th.category_icons.get().then_some(id)
}

fn module_window(th: &Theme, title: &str, id: &str, icon: Option<&str>, modules: &[Rc<Module>], win: [f64; 2]) -> Window {
    let mut view = containers::view(win[1] - th.s(128.0));
    view.scrollbar = false;
    view.list.spacing = 0.0;
    for m in modules {
        view.add(module_button(m, None)).expand_x();
    }
    let spec = WindowSpec { title, id: Some(id), icon, lead: None, padding: 0.0, spacing: 0.0, win };
    containers::window(th, spec, view)
}

/// `Utils.searchInWords(text, filter) > 0`
pub(super) fn in_words(text: &str, filter: &str) -> bool {
    let lower = text.to_lowercase();
    filter.is_empty() || (!filter.split(' ').all(str::is_empty) && filter.to_lowercase().split(' ').all(|w| lower.contains(w)))
}

/// `Utils.searchTextDefault`.
pub(super) fn matches(text: &str, filter: &str) -> bool {
    in_words(text, filter) || distance(filter, text) < text.encode_utf16().count() / 2
}

/// `Utils.levenshteinDistance(filter, text, 1, 8, 8)`.
pub(super) fn distance(from: &str, to: &str) -> usize {
    let (from, to): (Vec<char>, Vec<char>) = (from.to_lowercase().chars().collect(), to.to_lowercase().chars().collect());
    let (ins, sub, del) = (1, 8, 8);
    if from.is_empty() {
        return to.len() * ins;
    }
    if to.is_empty() {
        return from.len() * del;
    }
    let mut prev: Vec<usize> = (0..=to.len()).map(|j| j * ins).collect();
    for i in 1..=from.len() {
        let mut row = vec![i * del];
        for j in 1..=to.len() {
            let s = prev[j - 1] + if from[i - 1] == to[j - 1] { 0 } else { sub };
            row.push(s.min(prev[j] + del).min(row[j - 1] + ins));
        }
        prev = row;
    }
    prev[to.len()]
}

fn search_results(text: &str) -> VList {
    let mut list = VList::default();
    if text.is_empty() {
        return list;
    }
    let config = crate::systems::config::get();
    let (limit, aliases) = (config.module_search_count.get().max(0) as usize, config.module_aliases.get());
    let section = |title: &str, content: VList| {
        let mut s = containers::section(title, true, content, |_| {});
        s.spacing = 0.0;
        s
    };

    let mut titles: Vec<(usize, Rc<Module>, String)> = crate::modules::all()
        .into_iter()
        .map(|m| {
            let (mut title, mut score) = (m.title.clone(), distance(text, &m.title));
            if aliases {
                for alias in m.info.aliases {
                    let s = distance(text, alias);
                    if s < score {
                        (title, score) = (format!("{} ({alias})", m.title), s);
                    }
                }
            }
            (score, m, title)
        })
        .collect();
    titles.sort_by_key(|t| t.0);
    let mut by_settings: Vec<(usize, Rc<Module>)> = crate::modules::all()
        .into_iter()
        .map(|m| (m.settings.all().iter().map(|s| distance(text, s.title())).min().unwrap_or(usize::MAX), m))
        .collect();
    by_settings.sort_by_key(|t| t.0);

    if !titles.is_empty() {
        let mut content = VList { spacing: 0.0, ..VList::default() };
        for (_, m, title) in titles.into_iter().take(limit) {
            content.add(module_button(&m, Some(title))).expand_x();
        }
        list.add(section("Modules", content)).expand_x();
    }
    if !by_settings.is_empty() {
        let mut content = VList { spacing: 0.0, ..VList::default() };
        for (_, m) in by_settings.into_iter().take(limit) {
            content.add(module_button(&m, None)).expand_x();
        }
        list.add(section("Settings", content)).expand_x();
    }
    list
}

fn search_window(th: &Theme, win: [f64; 2]) -> Window {
    let mut view = containers::view(win[1] - th.s(128.0) - 20.0);
    view.scrollbar = false;
    let mut tb = text_box(
        || SEARCH.with_borrow(String::clone),
        |_, t| SEARCH.with_borrow_mut(|s| t.clone_into(s)),
    )
    .focused();
    tb.base.min_width = 140.0;
    tb.search = true;
    view.add(tb).expand_x();
    view.add(dynamic(|| SEARCH.with_borrow(String::clone), || Box::new(search_results(&SEARCH.with_borrow(String::clone)))))
        .expand_x();
    let spec = WindowSpec {
        title: "Search",
        id: Some("search"),
        icon: category_icon(th, "minecraft:compass"),
        lead: None,
        padding: 8.0,
        spacing: 3.0,
        win,
    };
    containers::window(th, spec, view)
}

/// `WCategoryController`: the windows side by side.
struct Controller {
    base: Base,
    cells: Vec<Cell>,
    win: [f64; 2],
}

impl Widget for Controller {
    base_impl!();
    fn children(&mut self) -> &mut [Cell] {
        &mut self.cells
    }
    fn place(&mut self, th: &Theme) {
        let (pad, h) = (th.s(4.0), th.s(40.0));
        let [win_w, win_h] = self.win;
        let (mut x, mut y) = (self.base.x + pad, self.base.y);
        for c in &mut self.cells {
            let (w, ch) = (c.widget.base().w, c.widget.base().h);
            if x + w > win_w {
                x += pad;
                y += h;
            }
            if x > win_w {
                x = (win_w / 2.0 - w / 2.0).max(0.0);
            }
            if y > win_h {
                y = (win_h / 2.0 - ch / 2.0).max(0.0);
            }
            (c.x, c.y, c.w, c.h) = (x, y, w, ch);
            let b = c.widget.base_mut();
            (b.x, b.y) = (x.round(), y.round());
            x += w + pad;
        }
    }
}

impl Container for Controller {
    fn cells(&mut self) -> &mut Vec<Cell> {
        &mut self.cells
    }
}

/// Ctrl/Cmd + C and V: what the Java screen in front copies and pastes.
pub fn clipboard(host: &dyn ClientHost, th: &Theme, page: &Page, paste: bool) {
    use crate::systems::{config, friends, macros};
    type Get = fn() -> Compound;
    type Set = fn(Compound);
    let (get, set): (Get, Set) = match page {
        Page::Tab(Tab::Modules) => (
            || {
                let list = crate::modules::all().iter().filter_map(|m| m.to_tag()).map(Tag::Compound).collect();
                let mut t = Compound::new();
                t.put("modules", Tag::list(list));
                t
            },
            |t| super::later(move |host| crate::modules::apply(host, &t)),
        ),
        Page::Tab(Tab::Config) => (config::to_tag, |t| config::from_tag(&t)),
        Page::Tab(Tab::Friends) => (friends::to_tag, |t| friends::from_tag(&t)),
        Page::Tab(Tab::Macros) => (macros::to_tag, |t| macros::from_tag(&t)),
        Page::Tab(Tab::Profiles) => (crate::systems::profiles::to_tag, |t| crate::systems::profiles::from_tag(&t)),
        Page::System(System::Proxies, _) => (crate::systems::proxies::to_tag, |t| crate::systems::proxies::from_tag(&t)),
        Page::System(System::Accounts, _) => (crate::systems::accounts::to_tag, |t| crate::systems::accounts::from_tag(&t)),
        Page::Tab(Tab::PathManager) => return,
        Page::Tab(Tab::Gui) => {
            if !paste {
                settings_ui::copy_nbt(host, &th.to_tag());
            } else if let Some(t) = settings_ui::paste_nbt(host) {
                if th.to_tag().0.iter().all(|(k, _)| t.contains(k)) {
                    th.from_tag(&t);
                }
            }
            return;
        }
        Page::Module(m) => {
            if !paste {
                settings_ui::copy_nbt(host, &module_tag(m));
            } else if let Some(t) = settings_ui::paste_nbt(host) {
                if t.str_or("name", "") == m.info.name {
                    m.settings.from_tag(&t.compound("settings"));
                }
            }
            return;
        }
        Page::Copied(f, _) => {
            f(host, paste);
            return;
        }
        Page::Tab(Tab::Hud) => {
            let hud = crate::systems::hud::get();
            if !paste {
                settings_ui::copy_nbt(host, &hud.to_tag());
            } else if let Some(t) = settings_ui::paste_nbt(host) {
                if hud.to_tag().0.iter().all(|(k, _)| t.contains(k)) {
                    hud.from_tag(&t);
                }
            }
            return;
        }
        Page::HudScreen(_, Some(e)) => {
            if !paste {
                settings_ui::copy_nbt(host, &e.to_tag());
            } else if let Some(t) = settings_ui::paste_nbt(host) {
                if e.to_tag().0.iter().all(|(k, _)| t.contains(k)) {
                    e.from_tag(&t);
                }
            }
            return;
        }
        Page::HudEditor(_) | Page::HudScreen(..) | Page::Custom(_) | Page::Stays(_) | Page::Locked(..) => return,
    };
    if !paste {
        settings_ui::copy_nbt(host, &get());
    } else if let Some(t) = settings_ui::paste_nbt(host) {
        // `NbtUtils.fromClipboard`: only a tag with this system's keys
        if get().0.iter().all(|(k, _)| t.contains(k)) {
            set(t);
        }
    }
}

/// Ctrl/Cmd + F.
pub fn focus_search(root: &mut dyn Widget) {
    let th = super::theme::get();
    visit(root, &mut |w| {
        let any = w as &mut dyn std::any::Any;
        if let Some(t) = any.downcast_mut::<TextBox>() {
            if t.search {
                t.focus_end();
            }
        } else if let Some(win) = any.downcast_mut::<Window>() {
            if win.id() == Some("search") {
                win.set_expanded(&th, true);
            }
        }
    });
}

fn modules_screen(th: &Theme, root: &mut Stack, win: [f64; 2]) {
    let config = crate::systems::config::get();
    let hidden = config.hidden_modules.get();
    let all = crate::modules::all();
    let mut controller = Controller { base: Base::default(), cells: Vec::new(), win };
    for category in Category::all() {
        let list: Vec<_> = all
            .iter()
            .filter(|m| m.info.category == category && !hidden.iter().any(|h| h == m.info.name))
            .cloned()
            .collect();
        if !list.is_empty() {
            let name = category.name();
            controller.add(module_window(th, name, name, category_icon(th, category.icon()), &list, win));
        }
    }
    controller.add(search_window(th, win));
    let mut favorites: Vec<_> = all.iter().filter(|m| m.favorite.get()).cloned().collect();
    if !favorites.is_empty() {
        favorites.sort_by_key(|m| m.info.name.to_lowercase());
        let icon = category_icon(th, "minecraft:nether_star");
        controller.add(module_window(th, "Favorites", "favorites", icon, &favorites, win));
    }
    root.add(controller);
    if th.modules_help_text.get() {
        let mut help = VList::default();
        help.add(label("Left click - Toggle module"));
        help.add(label("Right click - Open module settings"));
        root.add(help).pad(4.0).bottom();
    }
}

// ---------------------------------------------------------------- tab screens

fn tab_window(th: &Theme, title: &str, win: [f64; 2], fill: impl FnOnce(&mut containers::View)) -> Window {
    let mut view = containers::view(win[1] - th.s(128.0));
    view.only_when_over = false;
    fill(&mut view);
    let spec = WindowSpec { title, id: None, icon: None, lead: None, padding: 8.0, spacing: 3.0, win };
    containers::window(th, spec, view)
}

fn tab_screen(th: &Theme, tab: Tab, win: [f64; 2]) -> Box<dyn Widget> {
    let mut root = Stack::default();
    root.add(top_bar(tab)).top().center_x();
    match tab {
        Tab::Modules => modules_screen(th, &mut root, win),
        Tab::Config => {
            let config = crate::systems::config::get();
            config.settings.on_activated();
            let window = tab_window(th, tab.name(), win, |v| {
                v.add(settings_widget(th, &config.settings, win)).expand_x();
            });
            root.add(window).center_x();
        }
        Tab::Gui => {
            th.settings.on_activated();
            let window = tab_window(th, tab.name(), win, |v| tabs::gui_tab(th, v, win));
            root.add(window).center_x();
        }
        Tab::Hud => {
            crate::systems::hud::get().settings.on_activated();
            let window = tab_window(th, tab.name(), win, |v| super::hud_screens::tab(th, v, win));
            root.add(window).center_x();
        }
        Tab::PathManager => {
            crate::pathing::settings::all().on_activated();
            let window = tab_window(th, tab.name(), win, tabs::path_manager_tab);
            root.add(window).center_x();
        }
        Tab::Friends | Tab::Macros | Tab::Profiles => {
            let window = tab_window(th, tab.name(), win, |v| match tab {
                Tab::Friends => tabs::friends_tab(v),
                Tab::Macros => tabs::macros_tab(v),
                _ => tabs::profiles_tab(v),
            });
            root.add(window).center_x();
        }
    }
    Box::new(root)
}

// ---------------------------------------------------------------- module screen

/// `Modules.onBinding`.
fn bind_module(host: &mut dyn ClientHost, m: &Module, bind: Option<(String, u32)>) {
    match bind {
        Some((key, mods)) => {
            m.keybind.borrow_mut().set(&key, mods);
            let text = format!("Bound to (highlight){}(default).", m.keybind.borrow());
            m.info(host, &text);
        }
        None => {
            *m.keybind.borrow_mut() = crate::settings::Keybind::none();
            m.info(host, "Removed bind.");
        }
    }
}

/// `NbtUtils` on a module: its name and settings.
fn module_tag(m: &Module) -> Compound {
    let mut t = Compound::new();
    t.put_str("name", m.info.name);
    let settings = m.settings.to_tag();
    if !settings.0.is_empty() {
        t.put("settings", Tag::Compound(settings));
    }
    t
}

fn module_screen(th: &Theme, m: &Rc<Module>, win: [f64; 2]) -> Box<dyn Widget> {
    m.settings.on_activated();
    let mut view = containers::view(win[1] - th.s(128.0));
    view.only_when_over = false;

    view.add(multi_label(m.info.description, win[0] / 2.0));
    if !m.settings.groups().is_empty() {
        view.add(settings_widget(th, &m.settings, win)).expand_x();
    }
    if let Some(widget) = m.behaviour.try_borrow().ok().and_then(|b| b.widget()) {
        view.add(controls::separator("")).expand_x();
        let mut widget = widget;
        // only a `WContainer` gets the whole width
        let container = !widget.children().is_empty();
        let cell = view.add(widget);
        if container {
            cell.expand_x();
        }
    }

    let mut content = VList::default();
    let mut bind = HList::default();
    bind.add(label("Bind: "));
    let (g, s) = (m.clone(), m.clone());
    bind.add(key_button(
        move || g.keybind.borrow().clone(),
        move |cx, b| {
            let (m, b) = (s.clone(), b.map(|(k, mods)| (k.to_owned(), mods)));
            cx.later(move |host| bind_module(host, &m, b));
        },
    ))
    .expand_cell_x();
    let s = m.clone();
    bind.add(icon_button("reset", "Reset", move |_, _| *s.keybind.borrow_mut() = crate::settings::Keybind::none()))
        .expand_cell_x()
        .right();
    content.add(bind).expand_x();
    let mut release = HList::default();
    release.add(label("Toggle on bind release: "));
    let (g, s) = (m.clone(), m.clone());
    release.add(checkbox(move || g.toggle_on_bind_release.get(), move |_, v| s.toggle_on_bind_release.set(v)));
    content.add(release).expand_x();
    let mut feedback = HList::default();
    feedback.add(label("Chat Feedback: "));
    let (g, s) = (m.clone(), m.clone());
    feedback.add(checkbox(move || g.chat_feedback.get(), move |_, v| s.chat_feedback.set(v)));
    content.add(feedback).expand_x();
    view.add(containers::section("Bind", true, content, |_| {})).expand_x();

    view.add(controls::separator("")).expand_x();

    let mut bottom = HList::default();
    bottom.add(label("Active: "));
    let (g, s) = (m.clone(), m.clone());
    bottom
        .add(checkbox(
            move || g.is_active(),
            move |cx, v| {
                let m = s.clone();
                cx.later(move |host| {
                    if m.is_active() != v {
                        crate::modules::toggle(&m, host);
                    }
                });
            },
        ))
        .expand_cell_x();
    let mut sharing = HList::default();
    let s = m.clone();
    sharing.add(icon_button("copy", "Copy config", move |cx, _| {
        settings_ui::copy_nbt(cx.host, &module_tag(&s));
        cx.later(|host| {
            super::prompts::Prompt::new("Module copied!")
                .message("The settings for this module are now in your clipboard.")
                .message("You can also copy settings using Ctrl+C.")
                .message("Settings can be imported using Ctrl+V or the paste button.")
                .id("config-sharing-guide")
                .ok(host);
        });
    }));
    let s = m.clone();
    sharing.add(icon_button("paste", "Paste config", move |cx, _| {
        if let Some(t) = settings_ui::paste_nbt(cx.host) {
            if t.str_or("name", "") == s.info.name {
                s.settings.from_tag(&t.compound("settings"));
            }
        }
    }));
    bottom.add(sharing).right();
    view.add(bottom).expand_x();

    let (g, s) = (m.clone(), m.clone());
    let star = controls::favorite(move || g.favorite.get(), move |_, v| s.favorite.set(v));
    let spec = WindowSpec { title: &m.title, id: None, icon: None, lead: Some(star), padding: 8.0, spacing: 3.0, win };
    let mut root = Stack::default();
    root.add(containers::window(th, spec, view)).center_x();
    Box::new(root)
}
