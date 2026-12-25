//! `systems.hud.screens` and `gui.tabs.builtin.HudTab`.
use super::containers::{self, View};
use super::controls::{button, checkbox, confirmed_button, icon_button, label, minus, multi_label, plus, separator};
use super::render::Renderer;
use super::screens::matches;
use super::settings_ui::{settings_widget, window_root};
use super::textbox::text_box;
use super::theme::Theme;
use super::widget::{Base, Container, Cx, Ev, HList, VList, Widget, base_impl, dynamic};
use super::{Page, back, open, replace};
use crate::renderer::Color;
use crate::settings::{Settings, boolean};
use crate::systems::hud::{self, Element, Info, XAnchor, YAnchor};
use crate::snapper::{self, Snapper};
use std::cell::RefCell;
use std::rc::Rc;

// ---------------------------------------------------------------- tab

/// `HudTab.HudScreen`.
pub fn tab(th: &Theme, v: &mut View, win: [f64; 2]) {
    let hud = hud::get();
    v.add(settings_widget(th, &hud.settings, win)).expand_x();
    v.add(separator("")).expand_x();
    v.add(button("Edit", |cx, _| cx.later(|host| open(host, Page::HudEditor(Rc::default()))))).expand_x();
    let mut buttons = HList::default();
    buttons.add(confirmed_button("Clear", "Confirm", |_| hud::get().clear())).expand_x();
    buttons
        .add(confirmed_button("Reset to default elements", "Confirm", |_| hud::get().reset_to_default_elements()))
        .expand_x();
    v.add(buttons).expand_x();
    v.add(separator("")).expand_x();
    let mut bottom = HList::default();
    bottom.add(label("Active: "));
    bottom.add(checkbox(|| hud::get().active.get(), |_, on| hud::get().active.set(on))).expand_cell_x();
    bottom.add(icon_button("reset", "Reset", |_, _| hud::get().settings.reset()));
    v.add(bottom).expand_x();
}

// ---------------------------------------------------------------- editor

const SPLIT_LINES: Color = Color::rgba(255, 255, 255, 75);
const INACTIVE: [Color; 2] = [Color::rgba(200, 25, 25, 50), Color::rgba(200, 25, 25, 200)];
const HOVER: [Color; 2] = [Color::rgba(200, 200, 200, 50), Color::rgba(200, 200, 200, 200)];
const SELECTION: [Color; 2] = [Color::rgba(225, 225, 225, 25), Color::rgba(225, 225, 225, 100)];

/// `HudEditorScreen`.
#[derive(Default)]
pub struct Editor {
    snapper: Snapper,
    snap_box: Option<SelectionBox>,
    last: [i32; 2],
    pressed: bool,
    click: [i32; 2],
    selection: Vec<Rc<Element>>,
    moved: bool,
    dragging: bool,
    /// Selected only by the press that is under way.
    added: Option<Rc<Element>>,
    split_lines: f64,
}

fn frame(e: &Element) -> snapper::Frame {
    snapper::Frame { x: e.place.x.get(), y: e.place.y.get(), w: e.place.width(), h: e.place.height() }
}

/// `HudEditorScreen.SelectionBox`.
struct SelectionBox(snapper::Frame);

impl SelectionBox {
    fn new(selection: &[Rc<Element>]) -> Self {
        let (mut min, mut max) = ([i32::MAX; 2], [0; 2]);
        for f in selection.iter().map(|e| frame(e)) {
            for (i, values) in [[f.x, f.x2()], [f.y, f.y2()]].into_iter().enumerate() {
                for v in values {
                    if v < min[i] {
                        min[i] = v;
                    } else if v > max[i] {
                        max[i] = v;
                    }
                }
            }
        }
        let size = [0, 1].map(|i| max[i].wrapping_sub(min[i]));
        SelectionBox(snapper::Frame { x: min[0], y: min[1], w: size[0], h: size[1] })
    }
}

/// The box with the elements it moves.
struct Moved<'a>(&'a mut SelectionBox, &'a [Rc<Element>]);

impl snapper::Element for Moved<'_> {
    fn frame(&self) -> snapper::Frame {
        self.0.0
    }
    fn set_pos(&mut self, x: i32, y: i32) {
        let own = &mut self.0.0;
        for e in self.1 {
            e.place.set_pos(x + (e.place.x.get() - own.x), y + (e.place.y.get() - own.y));
        }
        (own.x, own.y) = (x, y);
    }
    fn move_by(&mut self, dx: i32, dy: i32) {
        let own = &mut self.0.0;
        let (last, border, win) = ([own.x, own.y], hud::get().border.get(), hud::window());
        // `Mth.clamp`, whose lower bound wins
        own.x = (own.x + dx).min(win[0] - own.w - border).max(border);
        own.y = (own.y + dy).min(win[1] - own.h - border).max(border);
        for e in self.1 {
            e.place.move_by(own.x - last[0], own.y - last[1]);
        }
    }
}

fn hovered([x, y]: [i32; 2]) -> Option<Rc<Element>> {
    hud::get().elements().into_iter().find(|e| {
        let f = frame(e);
        x >= f.x && x <= f.x + f.w && y >= f.y && y <= f.y + f.h
    })
}

fn quad(r: &mut Renderer, [x, y, w, h]: [i32; 4], [background, outline]: [Color; 2]) {
    let [x, y, w, h] = [x, y, w, h].map(f64::from);
    r.quad(x + 1.0, y + 1.0, w - 2.0, h - 2.0, background);
    r.quad(x, y, w, 1.0, outline);
    r.quad(x, y + h - 1.0, w, 1.0, outline);
    r.quad(x, y + 1.0, 1.0, h - 2.0, outline);
    r.quad(x + w - 1.0, y + 1.0, 1.0, h - 2.0, outline);
}

fn element(r: &mut Renderer, e: &Element, colors: [Color; 2]) {
    let f = frame(e);
    quad(r, [f.x, f.y, f.w, f.h], colors);
}

impl Editor {
    fn selected(&self, e: &Rc<Element>) -> bool {
        self.selection.iter().any(|s| Rc::ptr_eq(s, e))
    }
    /// The rectangle from where the press began: x1, y1, x2, y2.
    fn drawn(&self, [x, y]: [i32; 2]) -> [i32; 4] {
        let [cx, cy] = self.click;
        [cx.min(x), cy.min(y), cx.max(x), cy.max(y)]
    }
    fn fill_selection(&mut self, mouse: [i32; 2]) {
        let [x1, y1, x2, y2] = self.drawn(mouse);
        for e in hud::get().elements() {
            let f = frame(&e);
            if f.x <= x2 && f.x2() >= x1 && f.y <= y2 && f.y2() >= y1 {
                self.selection.push(e);
            }
        }
    }
    fn press(&mut self, mouse: [i32; 2], button: i32) {
        if button != 0 {
            return;
        }
        self.pressed = true;
        self.snap_box = None;
        match hovered(mouse) {
            Some(e) => {
                self.dragging = true;
                if !self.selected(&e) {
                    self.selection = vec![e.clone()];
                    self.added = Some(e);
                }
            }
            None => {
                self.dragging = false;
                self.selection.clear();
            }
        }
        self.click = mouse;
    }
    fn mouse_moved(&mut self, mouse: [i32; 2]) {
        if self.dragging && !self.selection.is_empty() {
            let own = self.snap_box.get_or_insert_with(|| SelectionBox::new(&self.selection));
            let others: Vec<_> = hud::get()
                .elements()
                .iter()
                .filter(|e| !self.selection.iter().any(|s| Rc::ptr_eq(s, e)))
                .map(|e| frame(e))
                .collect();
            let by = [mouse[0] - self.last[0], mouse[1] - self.last[1]];
            let range = hud::get().snapping_range.get();
            self.snapper.move_by(&mut Moved(own, &self.selection), &others, range, by[0], by[1]);
        }
        if self.pressed {
            self.moved = true;
        }
        self.last = mouse;
    }
    fn release(&mut self, cx: &mut Cx, mouse: [i32; 2], button: i32) {
        if button == 0 {
            self.pressed = false;
        }
        if let Some(added) = self.added.take() {
            self.selection.retain(|e| !Rc::ptr_eq(e, &added));
        }
        if self.moved {
            if button == 0 && !self.dragging {
                self.fill_selection(mouse);
            }
        } else if button == 0 {
            if let Some(e) = hovered(mouse) {
                e.toggle();
            }
        } else if button == 1 {
            let [x, y] = self.last;
            match hovered(mouse) {
                Some(e) => cx.later(move |host| open(host, element_page(e))),
                None => cx.later(move |host| open(host, add_page(x, y))),
            }
        }
        if button == 0 {
            self.snapper.unsnap();
            (self.moved, self.dragging) = (false, false);
        }
    }
    fn key(&mut self, cx: &Cx, key: &str) {
        if self.pressed {
            return;
        }
        match key.strip_prefix("key.keyboard.").unwrap_or(key) {
            "enter" | "keypad.enter" => {
                if let Some(e) = hovered(self.last) {
                    e.toggle();
                }
            }
            "delete" => match hovered(self.last) {
                Some(e) => e.remove(),
                None => self.selection.drain(..).for_each(|e| e.remove()),
            },
            key if !self.selection.is_empty() => {
                let held = |k| cx.host.is_key_down(k);
                let fast = held("key.keyboard.left.control") || held("key.keyboard.right.control");
                let by = if fast { 10 } else { 1 };
                let (dx, dy) = match key {
                    "up" => (0, -by),
                    "down" => (0, by),
                    "right" => (by, 0),
                    "left" => (-by, 0),
                    _ => (0, 0),
                };
                // moved without snapping
                self.selection.iter().for_each(|e| e.place.move_by(dx, dy));
            }
            _ => {}
        }
    }
    fn draw(&mut self, r: &mut Renderer, mouse: [i32; 2], delta: f64) {
        let lines = self.pressed && !self.selection.is_empty() && self.moved;
        if lines || self.split_lines > 0.0 {
            self.draw_split_lines(r, lines, delta);
        }
        for e in hud::get().elements() {
            if !e.active.get() {
                element(r, &e, INACTIVE);
            }
        }
        let choosing = self.pressed && !self.dragging;
        if choosing {
            self.fill_selection(mouse);
        }
        self.selection.iter().for_each(|e| element(r, e, HOVER));
        if choosing {
            self.selection.clear();
            let [x1, y1, x2, y2] = self.drawn(mouse);
            quad(r, [x1, y1, x2 - x1, y2 - y1], SELECTION);
        }
        if !self.pressed {
            if let Some(e) = hovered(mouse) {
                element(r, &e, HOVER);
            }
        }
    }
    fn draw_split_lines(&mut self, r: &mut Renderer, increment: bool, delta: f64) {
        let step = if increment { delta * 6.0 } else { -delta * 6.0 };
        self.split_lines = (self.split_lines + step).clamp(0.0, 1.0);
        let mut c = SPLIT_LINES;
        c.a = (c.a as f64 * self.split_lines) as i32;
        let [w, h] = hud::window().map(f64::from);
        let (w3, h3, step) = (w / 3.0, h / 3.0, w / 25.0);
        let lines = [[w3, 0.0, w3, h], [w3 * 2.0, 0.0, w3 * 2.0, h], [0.0, h3, w, h3], [0.0, h3 * 2.0, w, h3 * 2.0]];
        for [mut x, mut y, to_x, to_y] in lines {
            let (dx, dy) = if x == to_x { (0.0, step) } else { (step, 0.0) };
            loop {
                r.line_segment([x, y], [x + dx, y + dy], c);
                x += dx * 2.0;
                y += dy * 2.0;
                if x >= to_x && y >= to_y {
                    break;
                }
            }
        }
    }
}

pub struct EditorWidget {
    base: Base,
    editor: Rc<RefCell<Editor>>,
}

pub fn editor(editor: &Rc<RefCell<Editor>>, _win: [f64; 2]) -> EditorWidget {
    EditorWidget { base: Base::default(), editor: editor.clone() }
}

impl Widget for EditorWidget {
    base_impl!();
    fn draw(&mut self, _: &mut Cx, r: &mut Renderer, mouse: [f64; 2], delta: f64) {
        // not one of the theme's: it does not fade in
        let alpha = std::mem::replace(&mut r.alpha, 1.0);
        self.editor.borrow_mut().draw(r, mouse.map(|v| v as i32), delta);
        r.alpha = alpha;
    }
    fn mouse_moved(&mut self, _: &mut Cx, mouse: [f64; 2], last: [f64; 2]) {
        // a layout under a still mouse is not a drag
        if mouse == last && self.editor.borrow().pressed {
            return;
        }
        self.editor.borrow_mut().mouse_moved(mouse.map(|v| v as i32));
    }
    fn mouse_pressed(&mut self, _: &mut Cx, e: &Ev, _: bool) -> bool {
        self.editor.borrow_mut().press([e.x as i32, e.y as i32], e.button);
        false
    }
    fn mouse_released(&mut self, cx: &mut Cx, e: &Ev) -> bool {
        self.editor.borrow_mut().release(cx, [e.x as i32, e.y as i32], e.button);
        false
    }
    fn key_pressed(&mut self, cx: &mut Cx, key: &str, _: bool) -> bool {
        self.editor.borrow_mut().key(cx, key);
        false
    }
}

// ---------------------------------------------------------------- adding elements

/// What a line of the two lists adds: an element, or one with this preset.
#[derive(Clone)]
struct Choice {
    info: Rc<Info>,
    preset: Option<&'static str>,
}

impl Choice {
    /// `AddHudElementScreen.runObject`.
    fn run(&self, cx: &mut Cx, x: i32, y: i32) {
        let choice = self.clone();
        cx.later(move |host| {
            if choice.preset.is_none() && !choice.info.presets.is_empty() {
                return replace(host, presets_page(choice.info, x, y));
            }
            hud::get().add(&choice.info, choice.preset, x, y, None);
            back(host);
        });
    }
}

type First = Rc<RefCell<Option<Choice>>>;

fn search_bar(v: &mut View, typed: &Rc<RefCell<String>>) {
    let (get, set) = (typed.clone(), typed.clone());
    v.add(text_box(move || get.borrow().clone(), move |_, t| t.clone_into(&mut set.borrow_mut())).focused()).expand_x();
}

/// `AddHudElementScreen`.
fn add_page(x: i32, y: i32) -> Page {
    let (typed, first): (Rc<RefCell<String>>, First) = Default::default();
    let on_enter = first.clone();
    let enter = Rc::new(move |cx: &mut Cx| {
        if let Some(c) = &*on_enter.borrow() {
            c.run(cx, x, y);
        }
    });
    let root = window_root("Add Hud element".to_owned(), Some(enter), move |_, _, v| {
        search_bar(v, &typed);
        let (key, filter, first) = (typed.clone(), typed.clone(), first.clone());
        v.add(dynamic(move || key.borrow().clone(), move || Box::new(add_list(&filter.borrow(), &first, x, y)))).expand_x();
    });
    Page::HudScreen(root, None)
}

fn add_list(filter: &str, first: &First, x: i32, y: i32) -> VList {
    let mut items = Vec::new();
    for info in hud::get().infos.borrow().values() {
        if !info.presets.is_empty() && !filter.is_empty() {
            for p in &info.presets {
                let title = format!("{}  -  {}", info.title, p.title);
                items.push((title, Choice { info: info.clone(), preset: Some(p.title) }));
            }
        } else {
            items.push((info.title.clone(), Choice { info: info.clone(), preset: None }));
        }
    }
    items.retain(|(title, _)| matches(title, filter));
    *first.borrow_mut() = items.first().map(|i| i.1.clone());
    let mut list = VList::default();
    if items.is_empty() {
        return list;
    }
    let mut content = VList::default();
    for (title, choice) in items {
        let mut line = HList::default();
        line.add(label(title).tooltip(choice.info.description));
        let opens = choice.preset.is_none() && !choice.info.presets.is_empty();
        let run = move |cx: &mut Cx, _: i32| choice.run(cx, x, y);
        if opens {
            line.add(button(" > ", run)).expand_cell_x().right();
        } else {
            line.add(plus(run)).expand_cell_x().right();
        }
        content.add(line).expand_x();
    }
    list.add(containers::section("Meteor", true, content, |_| {})).expand_x();
    list
}

/// `HudElementPresetsScreen`; only its buttons add the element 9 pixels to the right.
fn presets_page(info: Rc<Info>, x: i32, y: i32) -> Page {
    let (typed, first): (Rc<RefCell<String>>, First) = Default::default();
    let on_enter = first.clone();
    let enter = Rc::new(move |cx: &mut Cx| {
        if let Some(c) = &*on_enter.borrow() {
            c.run(cx, x, y);
        }
    });
    let root = window_root(format!("Select preset for {}", info.title), Some(enter), move |_, _, v| {
        search_bar(v, &typed);
        let (key, filter, first, info) = (typed.clone(), typed.clone(), first.clone(), info.clone());
        let build = move || -> Box<dyn Widget> {
            let mut list = VList::default();
            *first.borrow_mut() = None;
            for p in info.presets.iter().filter(|p| matches(p.title, &filter.borrow())) {
                let choice = Choice { info: info.clone(), preset: Some(p.title) };
                first.borrow_mut().get_or_insert_with(|| choice.clone());
                let mut line = HList::default();
                line.add(label(p.title));
                line.add(plus(move |cx, _| choice.run(cx, x + 9, y))).expand_cell_x().right();
                list.add(line).expand_x();
            }
            Box::new(list)
        };
        v.add(dynamic(move || key.borrow().clone(), build)).expand_x();
    });
    Page::HudScreen(root, None)
}

// ---------------------------------------------------------------- one element

/// `HudElementScreen`'s own settings.
fn anchor_settings(e: &Rc<Element>) -> Settings {
    let settings = Settings::default();
    let g = settings.group("Anchors");
    let (now, on) = (e.clone(), e.clone());
    g.add(
        boolean("auto-anchors", "Automatically assigns anchors based on the position.", true)
            .on_module_activated(move |s| {
                s.set(now.place.auto_anchors.get());
            })
            .on_changed(move |auto| {
                if *auto {
                    on.place.update_anchors();
                }
                on.place.auto_anchors.set(*auto);
            }),
    );
    let (now, on, shown) = (e.clone(), e.clone(), e.clone());
    g.add(
        XAnchor::setting("x-anchor", "Horizontal anchor.", XAnchor::Left)
            .visible(move || !shown.place.auto_anchors.get())
            .on_module_activated(move |s| {
                s.set(now.place.x_anchor.get());
            })
            .on_changed(move |a| on.place.set_x_anchor(*a)),
    );
    let (now, on, shown) = (e.clone(), e.clone(), e.clone());
    g.add(
        YAnchor::setting("y-anchor", "Vertical anchor.", YAnchor::Top)
            .visible(move || !shown.place.auto_anchors.get())
            .on_module_activated(move |s| {
                s.set(now.place.y_anchor.get());
            })
            .on_changed(move |a| on.place.set_y_anchor(*a)),
    );
    settings
}

/// `HudElementScreen`.
fn element_page(e: Rc<Element>) -> Page {
    let (own, anchors) = (e.clone(), anchor_settings(&e));
    let root = window_root(e.info.title.clone(), None, move |th, win, v| {
        v.add(multi_label(own.info.description, win[0] / 2.0));
        if !own.settings.all().is_empty() {
            own.settings.on_activated();
            v.add(settings_widget(th, &own.settings, win)).expand_x();
        }
        anchors.on_activated();
        v.add(settings_widget(th, &anchors, win)).expand_x();
        v.add(separator("")).expand_x();
        let mut bottom = HList::default();
        bottom.add(label("Active:"));
        let (get, set, gone) = (own.clone(), own.clone(), own.clone());
        bottom.add(checkbox(
            move || get.active.get(),
            move |_, on| {
                if set.active.get() != on {
                    set.toggle();
                }
            },
        ));
        bottom
            .add(minus(move |cx, _| {
                gone.remove();
                cx.later(back);
            }))
            .expand_cell_x()
            .right();
        v.add(bottom).expand_x();
    });
    Page::HudScreen(root, Some(e))
}
