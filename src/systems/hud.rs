//! `systems.hud`: the HUD, its elements with their boxes, and `hud.nbt`.
use crate::hud::renderer::HudRenderer;
use crate::nbt::{Compound, Tag};
use crate::settings::{Keybind, Setting, SettingColor, Settings, boolean, colors, double, int, keybind, name_to_title};
use mod_api::{ClientHost, DrawContext};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

crate::meteor_enum!(
    pub enum XAnchor { Left => "Left", Center => "Center", Right => "Right" }
);
crate::meteor_enum!(
    pub enum YAnchor { Top => "Top", Center => "Center", Bottom => "Bottom" }
);
crate::meteor_enum!(
    pub enum Alignment { Auto => "Auto", Left => "Left", Center => "Center", Right => "Right" }
);

thread_local! {
    static HUD: OnceCell<Rc<Hud>> = const { OnceCell::new() };
    /// The window's size in pixels.
    static WINDOW: Cell<[i32; 2]> = const { Cell::new([1920, 1080]) };
    static CAN_UPDATE: Cell<bool> = const { Cell::new(false) };
}

pub fn get() -> Rc<Hud> {
    HUD.with(|h| h.get_or_init(|| Rc::new(Hud::new())).clone())
}

/// `Utils.getWindowWidth` and `getWindowHeight`.
pub fn window() -> [i32; 2] {
    WINDOW.get()
}

/// `HudEditorScreen.isOpen()`: the editor or one of its screens.
pub fn editor_open() -> bool {
    CAN_UPDATE.get() && crate::gui::hud_screen_open()
}

/// `HudElement.isInEditor()`.
pub fn in_editor() -> bool {
    !CAN_UPDATE.get() || editor_open()
}

/// `HudBox` and the place on screen of its element.
pub struct Place {
    pub x_anchor: Cell<XAnchor>,
    pub y_anchor: Cell<YAnchor>,
    pub box_x: Cell<i32>,
    pub box_y: Cell<i32>,
    width: Cell<i32>,
    height: Cell<i32>,
    pub auto_anchors: Cell<bool>,
    pub x: Cell<i32>,
    pub y: Cell<i32>,
}

impl Place {
    fn new() -> Self {
        Place {
            x_anchor: Cell::new(XAnchor::Left),
            y_anchor: Cell::new(YAnchor::Top),
            box_x: Cell::new(0),
            box_y: Cell::new(0),
            width: Cell::new(0),
            height: Cell::new(0),
            auto_anchors: Cell::new(true),
            x: Cell::new(0),
            y: Cell::new(0),
        }
    }
    pub fn width(&self) -> i32 {
        self.width.get()
    }
    pub fn height(&self) -> i32 {
        self.height.get()
    }
    /// The element's `(x, y, width, height)` on screen.
    pub fn rect(&self) -> [f64; 4] {
        [self.x.get(), self.y.get(), self.width(), self.height()].map(f64::from)
    }
    pub fn set_size(&self, width: f64, height: f64) {
        if width >= 0.0 {
            self.width.set(width.ceil() as i32);
        }
        if height >= 0.0 {
            self.height.set(height.ceil() as i32);
        }
    }
    pub fn set_x_anchor(&self, anchor: XAnchor) {
        if self.x_anchor.get() != anchor {
            let (x, w, win) = (self.render_x(), self.width(), window()[0]);
            self.box_x.set(match anchor {
                XAnchor::Left => x,
                XAnchor::Center => x + w / 2 - win / 2,
                XAnchor::Right => x + w - win,
            });
            self.x_anchor.set(anchor);
        }
    }
    pub fn set_y_anchor(&self, anchor: YAnchor) {
        if self.y_anchor.get() != anchor {
            let (y, h, win) = (self.render_y(), self.height(), window()[1]);
            self.box_y.set(match anchor {
                YAnchor::Top => y,
                YAnchor::Center => y + h / 2 - win / 2,
                YAnchor::Bottom => y + h - win,
            });
            self.y_anchor.set(anchor);
        }
    }
    pub fn update_anchors(&self) {
        self.set_x_anchor(self.x_anchor_at(self.render_x() as f64));
        self.set_y_anchor(self.y_anchor_at(self.render_y() as f64));
    }
    /// `HudBox.move`, then the element's `updatePos`.
    pub fn move_by(&self, dx: i32, dy: i32) {
        self.box_x.set(self.box_x.get().wrapping_add(dx));
        self.box_y.set(self.box_y.get().wrapping_add(dy));
        if self.auto_anchors.get() {
            self.update_anchors();
        }
        let border = get().border.get();
        match self.x_anchor.get() {
            XAnchor::Left if self.box_x.get() < border => self.box_x.set(border),
            XAnchor::Right if self.box_x.get() > border => self.box_x.set(border),
            _ => {}
        }
        match self.y_anchor.get() {
            YAnchor::Top if self.box_y.get() < border => self.box_y.set(border),
            YAnchor::Bottom if self.box_y.get() > border => self.box_y.set(border),
            _ => {}
        }
        self.update_pos();
    }
    /// `HudElement.setPos`.
    pub fn set_pos(&self, x: i32, y: i32) {
        if self.auto_anchors.get() {
            self.box_x.set(x);
            self.box_y.set(y);
            self.x_anchor.set(XAnchor::Left);
            self.y_anchor.set(YAnchor::Top);
            self.update_anchors();
        } else {
            self.box_x.set(self.box_x.get() + (x - self.x.get()));
            self.box_y.set(self.box_y.get() + (y - self.y.get()));
        }
        self.update_pos();
    }
    fn x_anchor_at(&self, x: f64) -> XAnchor {
        let split = window()[0] as f64 / 3.0;
        match (x <= split, x + self.width() as f64 >= split * 2.0) {
            (true, false) => XAnchor::Left,
            (false, true) => XAnchor::Right,
            _ => XAnchor::Center,
        }
    }
    fn y_anchor_at(&self, y: f64) -> YAnchor {
        let split = window()[1] as f64 / 3.0;
        match (y <= split, y + self.height() as f64 >= split * 2.0) {
            (true, false) => YAnchor::Top,
            (false, true) => YAnchor::Bottom,
            _ => YAnchor::Center,
        }
    }
    pub fn render_x(&self) -> i32 {
        let win = window()[0];
        match self.x_anchor.get() {
            XAnchor::Left => self.box_x.get(),
            XAnchor::Center => win / 2 - self.width() / 2 + self.box_x.get(),
            XAnchor::Right => win - self.width() + self.box_x.get(),
        }
    }
    pub fn render_y(&self) -> i32 {
        let win = window()[1];
        match self.y_anchor.get() {
            YAnchor::Top => self.box_y.get(),
            YAnchor::Center => win / 2 - self.height() / 2 + self.box_y.get(),
            YAnchor::Bottom => win - self.height() + self.box_y.get(),
        }
    }
    pub fn update_pos(&self) {
        self.x.set(self.render_x());
        self.y.set(self.render_y());
    }
    /// `HudBox.alignX`: where a line `width` wide starts in `own` pixels.
    pub fn align_x(&self, own: f64, width: f64, alignment: Alignment) -> f64 {
        let anchor = match alignment {
            Alignment::Auto => self.x_anchor.get(),
            Alignment::Left => XAnchor::Left,
            Alignment::Center => XAnchor::Center,
            Alignment::Right => XAnchor::Right,
        };
        match anchor {
            XAnchor::Left => 0.0,
            XAnchor::Center => own / 2.0 - width / 2.0,
            XAnchor::Right => own - width,
        }
    }
    fn to_tag(&self) -> Compound {
        let mut t = Compound::new();
        t.put_str("x-anchor", self.x_anchor.get().text()).put_str("y-anchor", self.y_anchor.get().text());
        t.put_int("x", self.box_x.get()).put_int("y", self.box_y.get());
        t
    }
    fn from_tag(&self, t: &Compound) {
        let named = |k: &str| t.str_or(k, "").to_owned();
        if let Some(a) = [XAnchor::Left, XAnchor::Center, XAnchor::Right].into_iter().find(|a| a.text() == named("x-anchor")) {
            self.x_anchor.set(a);
        }
        if let Some(a) = [YAnchor::Top, YAnchor::Center, YAnchor::Bottom].into_iter().find(|a| a.text() == named("y-anchor")) {
            self.y_anchor.set(a);
        }
        self.box_x.set(t.int_or("x", self.box_x.get()));
        self.box_y.set(t.int_or("y", self.box_y.get()));
    }
}

/// `calculateSize()`, which an element's settings call: put in once they exist.
#[derive(Clone, Default)]
pub struct Late(Rc<RefCell<Option<Rc<dyn Fn()>>>>);

impl Late {
    pub fn set(&self, f: impl Fn() + 'static) {
        *self.0.borrow_mut() = Some(Rc::new(f));
    }
    pub fn call(&self) {
        let f = self.0.borrow().clone();
        if let Some(f) = f {
            f();
        }
    }
}

/// The overridable methods of `HudElement`.
#[allow(unused_variables)]
pub trait Behaviour {
    fn tick(&mut self, r: &HudRenderer) {}
    fn render(&mut self, r: &mut HudRenderer) {}
    fn font_changed(&mut self) {}
    /// `KeyInputEvent` and `MouseClickEvent`: an element that listens does so while the HUD is off.
    fn key(&mut self, key: &str, action: mod_api::KeyAction) {}
}

pub type Factory = fn(&Settings, &Rc<Place>) -> Box<dyn Behaviour>;

pub struct Preset {
    pub title: &'static str,
    pub apply: Box<dyn Fn(&Settings)>,
}

/// `HudElementInfo`; every one is in the group "Meteor".
pub struct Info {
    pub name: &'static str,
    pub title: String,
    pub description: &'static str,
    pub presets: Vec<Preset>,
    factory: Factory,
}

impl Info {
    pub fn new(name: &'static str, description: &'static str, factory: Factory) -> Info {
        Info { name, title: name_to_title(name), description, presets: Vec::new(), factory }
    }
    /// `addPreset`, which keeps them in the order of their titles.
    pub fn preset(&mut self, title: &'static str, apply: impl Fn(&Settings) + 'static) {
        self.presets.push(Preset { title, apply: Box::new(apply) });
        self.presets.sort_by_key(|p| p.title);
    }
    pub fn create(self: &Rc<Self>) -> Rc<Element> {
        let (settings, place) = (Settings::default(), Rc::new(Place::new()));
        let behaviour = (self.factory)(&settings, &place);
        Rc::new(Element { info: self.clone(), active: Cell::new(true), settings, place, behaviour: RefCell::new(behaviour) })
    }
}

/// `HudElement`.
pub struct Element {
    pub info: Rc<Info>,
    pub active: Cell<bool>,
    pub settings: Settings,
    pub place: Rc<Place>,
    behaviour: RefCell<Box<dyn Behaviour>>,
}

impl Element {
    pub fn toggle(&self) {
        self.active.set(!self.active.get());
    }
    pub fn remove(&self) {
        get().elements.borrow_mut().retain(|e| !std::ptr::eq(&**e, self));
    }
    pub fn to_tag(&self) -> Compound {
        let mut t = Compound::new();
        t.put_str("name", self.info.name).put_bool("active", self.active.get());
        t.put("settings", Tag::Compound(self.settings.to_tag()));
        t.put("box", Tag::Compound(self.place.to_tag()));
        t.put_bool("autoAnchors", self.place.auto_anchors.get());
        t
    }
    pub fn from_tag(&self, t: &Compound) {
        self.settings.reset();
        self.active.set(t.bool_or("active", self.active.get()));
        self.settings.from_tag(&t.compound("settings"));
        self.place.from_tag(&t.compound("box"));
        self.place.auto_anchors.set(t.bool_or("autoAnchors", self.place.auto_anchors.get()));
        self.place.update_pos();
    }
}

pub struct Hud {
    pub active: Rc<Cell<bool>>,
    pub settings: Settings,
    /// By name, as Java's `TreeMap`.
    pub infos: RefCell<BTreeMap<&'static str, Rc<Info>>>,
    pub custom_font: Setting<bool>,
    hide_in_menus: Setting<bool>,
    pub text_scale: Setting<f64>,
    pub text_colors: Setting<Vec<SettingColor>>,
    pub border: Setting<i32>,
    pub snapping_range: Setting<i32>,
    elements: RefCell<Vec<Rc<Element>>>,
    /// Saved elements of a mod that has not added them yet, and where they go.
    missing: RefCell<Vec<(usize, Compound)>>,
    reset_to_default: Cell<bool>,
}

impl Hud {
    fn new() -> Hud {
        let settings = Settings::default();
        let active = Rc::new(Cell::new(false));
        let general = settings.default_group();
        let editor = settings.group("Editor");
        let bind = settings.group("Bind");
        let custom_font = general.add(
            boolean("custom-font", "Text will use custom font.", true).on_changed(|_| get().font_changed()),
        );
        let hide_in_menus = general.add(boolean(
            "hide-in-menus",
            "Hides the meteor hud when in inventory screens or game menus.",
            false,
        ));
        let text_scale =
            general.add(double("text-scale", "Scale of text if not overridden by the element.", 1.0).min(0.5).slider(0.5, 3));
        let text_colors = general.add(colors("text-colors", "Colors used for the Text element.", &[
            SettingColor::new(255, 255, 255),
            SettingColor::new(175, 175, 175),
            SettingColor::new(25, 225, 25),
            SettingColor::new(225, 25, 25),
        ]));
        let border = editor.add(int("border", "Space around the edges of the screen.", 4).slider_max(20));
        let snapping_range = editor.add(int("snapping-range", "Snapping range in editor.", 10).slider_max(20));
        let on = active.clone();
        bind.add(keybind("bind", "", Keybind::none()).action(move || on.set(!on.get())));
        Hud {
            active,
            settings,
            infos: RefCell::new(crate::hud::infos().into_iter().map(|i| (i.name, Rc::new(i))).collect()),
            custom_font,
            hide_in_menus,
            text_scale,
            text_colors,
            border,
            snapping_range,
            elements: RefCell::default(),
            missing: RefCell::default(),
            reset_to_default: Cell::new(false),
        }
    }
    pub fn elements(&self) -> Vec<Rc<Element>> {
        self.elements.borrow().clone()
    }
    fn info(&self, name: &str) -> Rc<Info> {
        self.infos.borrow()[name].clone()
    }
    /// An element of another mod (`Hud.register`), from its `client_setup`: Meteor has read `hud.nbt` by then.
    pub fn register(&self, info: Info) {
        let info = Rc::new(info);
        self.infos.borrow_mut().insert(info.name, info.clone());
        let (own, rest) = self.missing.take().into_iter().partition(|(_, c)| c.str_or("name", "") == info.name);
        self.missing.replace(rest);
        let own: Vec<(usize, Compound)> = own;
        for (at, tag) in own {
            let e = info.create();
            e.from_tag(&tag);
            let mut elements = self.elements.borrow_mut();
            let at = at.min(elements.len());
            elements.insert(at, e);
        }
    }
    fn font_changed(&self) {
        for e in self.elements() {
            if let Ok(mut b) = e.behaviour.try_borrow_mut() {
                b.font_changed();
            }
        }
    }
    /// `CustomFontChangedEvent`.
    pub fn custom_font_changed(&self) {
        if self.custom_font.get() {
            self.font_changed();
        }
    }
    /// `add(info or preset, x, y, anchors)`; without anchors they follow from the place.
    pub fn add(&self, info: &Rc<Info>, preset: Option<&str>, x: i32, y: i32, anchors: Option<(XAnchor, YAnchor)>) {
        let e = info.create();
        if let Some(p) = preset.and_then(|t| info.presets.iter().find(|p| p.title == t)) {
            (p.apply)(&e.settings);
        }
        e.place.box_x.set(x);
        e.place.box_y.set(y);
        match anchors {
            None => e.place.update_anchors(),
            Some((x, y)) => {
                e.place.x_anchor.set(x);
                e.place.y_anchor.set(y);
            }
        }
        self.elements.borrow_mut().push(e);
    }
    pub fn clear(&self) {
        self.elements.borrow_mut().clear();
    }
    pub fn reset_to_default_elements(&self) {
        self.reset_to_default.set(true);
    }
    fn add_default_elements(&self, r: &HudRenderer) {
        self.clear();
        let h = r.text_height(true, r.default_scale()).ceil() as i32;
        let text = |preset, x, y, at| self.add(&self.info("text"), Some(preset), x, y, Some(at));
        for (i, preset) in ["Watermark", "FPS", "TPS", "Ping", "Speed"].into_iter().enumerate() {
            text(preset, 4, 4 + h * i as i32, (XAnchor::Left, YAnchor::Top));
        }
        self.add(&self.info("active-modules"), None, -4, 4, Some((XAnchor::Right, YAnchor::Top)));
        for (i, preset) in ["Position", "Opposite Position", "Rotation"].into_iter().enumerate() {
            text(preset, -4, -4 - h * i as i32, (XAnchor::Right, YAnchor::Bottom));
        }
    }
    fn note(host: &dyn ClientHost) {
        let [w, h] = crate::utils::window(host);
        WINDOW.set([w as i32, h as i32]);
        CAN_UPDATE.set(host.local_player().is_some());
    }
    /// `TickEvent.Post`.
    pub fn tick(&self, host: &dyn ClientHost) {
        Self::note(host);
        crate::hud::tick(host);
        let r = HudRenderer::new(host, 0.0);
        if self.reset_to_default.replace(false) {
            self.add_default_elements(&r);
        }
        if !self.active.get() && !editor_open() {
            return;
        }
        for e in self.elements() {
            if e.active.get() || in_editor() {
                e.behaviour.borrow_mut().tick(&r);
            }
        }
    }
    /// `Render2DEvent`. `hidden`: F1.
    pub fn render(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, hidden: bool, delta: f64) {
        Self::note(host);
        let editor = editor_open();
        let other_screen = host.current_screen().is_some() && !crate::gui::is_open(host);
        if !CAN_UPDATE.get() || !(self.active.get() || editor) || (self.hide_in_menus.get() && other_screen) {
            return;
        }
        if (hidden || host.debug_overlay_visible()) && !editor {
            return;
        }
        let mut r = HudRenderer::new(host, delta);
        let mut tasks = Vec::new();
        for e in self.elements() {
            e.place.update_pos();
            if e.active.get() || in_editor() {
                e.behaviour.borrow_mut().render(&mut r);
                tasks.append(&mut r.take_posts());
            }
        }
        r.flush();
        for post in tasks {
            post(&mut r);
        }
        r.finish(draw);
    }
    pub fn key(&self, key: &str, action: mod_api::KeyAction) {
        for e in self.elements.borrow().iter() {
            if let Ok(mut b) = e.behaviour.try_borrow_mut() {
                b.key(key, action);
            }
        }
    }
    /// `KeybindSetting`'s own listener.
    pub fn setting_key_actions(&self, key: &str, modifiers: u32) {
        for action in self.settings.all().iter().filter_map(|s| s.key_action(key, modifiers)) {
            action();
        }
    }
    pub fn update_rainbow(&self, rgb: [i32; 3]) {
        self.settings.update_rainbow(rgb);
        self.elements.borrow().iter().for_each(|e| e.settings.update_rainbow(rgb));
    }
    pub fn to_tag(&self) -> Compound {
        let mut t = Compound::new();
        t.put_int("__version__", 1).put_bool("active", self.active.get());
        t.put("settings", Tag::Compound(self.settings.to_tag()));
        let mut elements: Vec<Tag> = self.elements.borrow().iter().map(|e| Tag::Compound(e.to_tag())).collect();
        // the elements of a mod that is not there now wait for it
        for (at, c) in self.missing.borrow().iter() {
            elements.insert((*at).min(elements.len()), Tag::Compound(c.clone()));
        }
        t.put("elements", Tag::list(elements));
        t
    }
    pub fn from_tag(&self, t: &Compound) {
        if !t.contains("__version__") {
            return self.reset_to_default_elements();
        }
        self.active.set(t.bool_or("active", self.active.get()));
        self.settings.from_tag(&t.compound("settings"));
        self.clear();
        self.missing.borrow_mut().clear();
        for (i, c) in t.list("elements").iter().filter_map(Tag::as_compound).enumerate() {
            let info = self.infos.borrow().get(c.str_or("name", "")).cloned();
            let Some(info) = info else {
                self.missing.borrow_mut().push((i, c.clone()));
                continue;
            };
            let e = info.create();
            e.from_tag(c);
            self.elements.borrow_mut().push(e);
        }
    }
}

pub fn load() {
    let hud = get();
    match super::read("hud") {
        Some(t) => hud.from_tag(&t),
        None => hud.reset_to_default_elements(),
    }
}

pub fn save() {
    super::write("hud", &get().to_tag());
}
