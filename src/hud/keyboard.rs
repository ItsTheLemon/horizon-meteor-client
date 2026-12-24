//! `systems.hud.elements.keyboard.KeyboardHud`.
use super::renderer::HudRenderer;
use crate::nbt::{Compound, Tag};
use crate::renderer::Color;
use crate::settings::color::{hsb_to_rgb, rgb_to_hsb};
use crate::settings::{Def, Keybind, Kind, Setting, SettingColor, Settings, Value, boolean, color, double};
use crate::systems::hud::{Behaviour, Info, Late, Place};
use mod_api::{ClientHost, KeyAction};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

crate::meteor_enum!(
    pub enum Align { Left => "Left", Center => "Center", Right => "Right" }
);
crate::meteor_enum!(
    pub enum Preset { Movement => "Movement", Clicks => "Clicks", Actions => "Actions", Hotbar => "Hotbar", Keyboard => "Keyboard", Custom => "Custom" }
);
crate::meteor_enum!(
    pub enum KeyboardLayout { ANSI => "ANSI", ISO => "ISO" }
);
struct Set {
    preset: Setting<Preset>,
    custom_keys: Setting<KeyList>,
    scale: Setting<f64>,
    spacing: Setting<f64>,
    keyboard_layout: Setting<KeyboardLayout>,
    show_cps: Setting<bool>,
    alignment: Setting<Align>,
    pressed_color: Setting<SettingColor>,
    unpressed_color: Setting<SettingColor>,
    color_fade: Setting<bool>,
    fade_time: Setting<f64>,
    text_color: Setting<SettingColor>,
    border: Setting<bool>,
    border_color: Setting<SettingColor>,
    border_width: Setting<f64>,
    opacity: Setting<f64>,
    background: Setting<bool>,
    background_color: Setting<SettingColor>,
}

fn set(settings: &Settings, calc: &Late, changed: &Late) -> Set {
    let g_color = settings.group("Color");
    let g_border = settings.group("Border");
    let g_background = settings.group("Background");
    let g_general = settings.default_group();
    let preset = g_general.add(Preset::setting("preset", "Which keys to display.", Preset::Movement).on_changed({ let changed = changed.clone(); move |_| changed.call() }));
    let custom_keys = g_general.add(
        Def::new("custom-keys", "Configure the custom keys display.", KeyList(Vec::new()), Kind::Keys)
            .visible({ let preset = preset.clone(); move || preset.get() == Preset::Custom })
            .on_changed({ let changed = changed.clone(); move |_| changed.call() }),
    );
    let scale = g_general.add(double("scale", "Scale of the keyboard.", 1.5).min(0.5).slider(0.5, 5).decimal_places(1).on_changed({ let calc = calc.clone(); move |_| calc.call() }));
    let spacing = g_general.add(double("spacing", "Spacing between keys.", 1.0).min(0).slider(0, 10).decimal_places(1).visible({ let preset = preset.clone(); move || preset.get() != Preset::Custom }).on_changed({ let changed = changed.clone(); move |_| changed.call() }));
    let keyboard_layout = g_general.add(KeyboardLayout::setting("keyboard-layout", "Physical keyboard layout (ANSI or ISO).", KeyboardLayout::ANSI).visible({ let preset = preset.clone(); move || preset.get() == Preset::Keyboard }).on_changed({ let changed = changed.clone(); move |_| changed.call() }));
    let show_cps = g_general.add(boolean("Show CPS", "Shows clicks per second on keys.", false).visible({ let preset = preset.clone(); move || preset.get() != Preset::Custom }).on_changed({ let changed = changed.clone(); move |_| changed.call() }));
    let alignment = g_general.add(Align::setting("alignment", "Horizontal alignment of the text.", Align::Center));
    let pressed_color = g_color.add(color("pressed-color", "Color of pressed keys.", SettingColor::rgba(200, 200, 200, 100)));
    let unpressed_color = g_color.add(color("unpressed-color", "Color of unpressed keys.", SettingColor::rgba(0, 0, 0, 100)));
    let color_fade = g_color.add(boolean("color-fade", "Whether to fade the key color when pressing/unpressing.", false));
    let fade_time = g_color.add(double("fade-time", "How long to fade the color for, in seconds.", 0.1).visible({ let color_fade = color_fade.clone(); move || color_fade.get() }).min(0.01).slider(0.01, 0.5).decimal_places(2));
    let text_color = g_color.add(color("text-color", "Color of the key name.", SettingColor::new(255, 255, 255)));
    let border = g_border.add(boolean("border", "Draw a border around keys.", false));
    let border_color = g_border.add(color("border-color", "Color of the key border.", SettingColor::rgba(255, 255, 255, 200)).visible({ let border = border.clone(); move || border.get() }));
    let border_width = g_border.add(double("border-width", "Width of the key border.", 1.0).visible({ let border = border.clone(); move || border.get() }).min(0.5).slider(0.5, 5));
    let opacity = g_color.add(double("opacity", "Opacity of the whole element.", 1.0).min(0).max(1).slider_max(1));
    let background = g_background.add(boolean("background", "Displays background.", false));
    let background_color = g_background.add(color("background-color", "Color used for the background.", SettingColor::rgba(25, 25, 25, 50)).visible({ let background = background.clone(); move || background.get() }));
    Set { preset, custom_keys, scale, spacing, keyboard_layout, show_cps, alignment, pressed_color, unpressed_color, color_fade, fade_time, text_color, border, border_color, border_width, opacity, background, background_color }
}

/// Every key unit is 35 wide; the row of function keys stands 15 apart.
const UNIT: f64 = 35.0;
const FUNCTION_ROW_GAP: f64 = 15.0;

#[derive(Clone, Debug, PartialEq)]
enum Source {
    /// A vanilla key mapping, by its id.
    Option(String),
    Bind(Keybind),
}

/// `KeyboardHud.Key`; the setting's list and the drawn list share each one.
#[derive(Debug)]
pub struct Key {
    pub name: RefCell<String>,
    source: RefCell<Source>,
    pub x: Cell<f64>,
    pub y: Cell<f64>,
    pub width: Cell<f64>,
    pub height: Cell<f64>,
    pub show_cps: Cell<bool>,
    /// `IsoEnterKey.topBarStartX`.
    top_bar: Option<f64>,
    clicks: RefCell<Vec<i64>>,
    pressed: Cell<bool>,
    delta: Cell<f32>,
}

impl Key {
    fn make(source: Source, name: &str, [x, y, width, height]: [f64; 4]) -> Key {
        Key {
            name: RefCell::new(name.to_owned()),
            source: RefCell::new(source),
            x: Cell::new(x),
            y: Cell::new(y),
            width: Cell::new(width),
            height: Cell::new(height),
            show_cps: Cell::new(false),
            top_bar: None,
            clicks: RefCell::default(),
            pressed: Cell::new(false),
            delta: Cell::new(0.0),
        }
    }
    /// `new Key()`.
    pub fn new() -> Key {
        Key::make(Source::Bind(Keybind::key("key.keyboard.space")), "", [0.0, 0.0, 60.0, 40.0])
    }
    fn from_tag(t: &Compound) -> Key {
        let mut bind = Keybind::none();
        bind.from_tag(&t.compound("key"));
        let size = [("x", 0.0), ("y", 0.0), ("width", 60.0), ("height", 60.0)].map(|(k, d)| t.double_or(k, d));
        let key = Key::make(Source::Bind(bind), t.str_or("name", ""), size);
        key.show_cps.set(t.bool_or("showCps", false));
        key
    }
    fn to_tag(&self) -> Compound {
        let mut t = Compound::new();
        t.put("key", Tag::Compound(self.keybind().to_tag()));
        t.put_str("name", self.name.borrow().clone());
        t.put_double("x", self.x.get()).put_double("y", self.y.get());
        t.put_double("width", self.width.get()).put_double("height", self.height.get());
        t.put_bool("showCps", self.show_cps.get());
        t
    }
    pub fn keybind(&self) -> Keybind {
        match &*self.source.borrow() {
            Source::Bind(k) => k.clone(),
            Source::Option(_) => Keybind::none(),
        }
    }
    pub fn set_keybind(&self, k: Keybind) {
        *self.source.borrow_mut() = Source::Bind(k);
    }
    fn bound(&self) -> String {
        match &*self.source.borrow() {
            Source::Bind(k) => k.key.clone(),
            Source::Option(id) => bound(id),
        }
    }
    fn label(&self) -> String {
        if !self.name.borrow().is_empty() {
            return self.name.borrow().clone();
        }
        match &*self.source.borrow() {
            Source::Bind(k) => short_name(&k.to_string()),
            Source::Option(id) => short_name(&crate::settings::keybind::display_name(&bound(id))),
        }
    }
    fn update(&self, action: KeyAction) {
        self.pressed.set(action != KeyAction::Release);
        if action == KeyAction::Press && self.show_cps.get() {
            self.clicks.borrow_mut().push(crate::utils::millis());
        }
    }
    fn cps(&self) -> usize {
        let now = crate::utils::millis();
        let mut clicks = self.clicks.borrow_mut();
        clicks.retain(|c| c + 1000 >= now);
        clicks.len()
    }
}

/// `CustomKeyListSetting`'s value. Two lists are the same when they hold the same keys.
#[derive(Clone, Debug)]
pub struct KeyList(pub Vec<Rc<Key>>);

impl PartialEq for KeyList {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len() && self.0.iter().zip(&other.0).all(|(a, b)| Rc::ptr_eq(a, b))
    }
}

impl Value for KeyList {
    fn save(&self, _: &Kind, t: &mut Compound) {
        t.put("value", Tag::list(self.0.iter().map(|k| Tag::Compound(k.to_tag())).collect()));
    }
    fn load(_: &Self, _: &Kind, t: &Compound) -> Self {
        KeyList(t.list("value").iter().filter_map(Tag::as_compound).map(|c| Rc::new(Key::from_tag(c))).collect())
    }
    fn parse(_: &Self, _: &Kind, _: &str) -> Option<Self> {
        Some(KeyList(Vec::new()))
    }
    /// It starts with one key, though its default is an empty list.
    fn initial(_: &Self) -> Self {
        KeyList(vec![Rc::new(Key::new())])
    }
}

/// What the GUI's button opens Meteor with, beside the vanilla mappings.
const OPEN_GUI: &str = "meteor-client.open-gui";

thread_local! {
    /// The key each mapping is on now.
    static BOUND: RefCell<HashMap<String, String>> = RefCell::default();
    static WANTED: Cell<bool> = const { Cell::new(false) };
    static AGE: Cell<u32> = const { Cell::new(0) };
}

fn bound(id: &str) -> String {
    BOUND.with_borrow(|b| b.get(id).cloned()).unwrap_or_else(|| crate::settings::keybind::UNKNOWN.to_owned())
}

/// Reads the key mappings while a keyboard is on the HUD.
pub fn tick(host: &dyn ClientHost) {
    if !WANTED.replace(false) {
        return;
    }
    let age = AGE.get();
    AGE.set((age + 1) % 20);
    if age == 0 {
        let all = host.all_keybinds().into_iter().filter_map(|k| match &*k.owner {
            "" => Some((k.id, k.key)),
            crate::ID if k.id == crate::gui::OPEN_GUI => Some((OPEN_GUI.to_owned(), k.key)),
            _ => None,
        });
        BOUND.set(all.collect());
    }
}

/// `LayoutContext`.
struct Layout {
    gap: f64,
    keys: Vec<Key>,
}

impl Layout {
    fn ux(&self, units: f64) -> f64 {
        units * (UNIT + self.gap)
    }
    fn uy(&self, rows: i32) -> f64 {
        self.ux(rows as f64) + if rows > 0 { FUNCTION_ROW_GAP } else { 0.0 }
    }
    /// `KeyDimensions.toPixels`.
    fn px(&self, units: f64) -> f64 {
        units * UNIT + (units - 1.0) * self.gap
    }
    fn option(&mut self, id: &str, name: &str, x: f64, y: f64, units: f64) {
        let size = [x, y, self.px(units), self.px(1.0)];
        self.keys.push(Key::make(Source::Option(id.to_owned()), name, size));
    }
    fn named(&mut self, key: &str, name: &str, x: f64, y: f64, units: f64) {
        let size = [x, y, self.px(units), self.px(1.0)];
        self.keys.push(Key::make(Source::Bind(Keybind::key(&format!("key.keyboard.{key}"))), name, size));
    }
    /// Keys one unit wide side by side.
    fn row(&mut self, keys: &str, x: f64, y: f64) {
        for (i, key) in keys.split(' ').enumerate() {
            self.named(key, "", x + self.ux(i as f64), y, 1.0);
        }
    }
    /// Keys of their own widths side by side.
    fn run(&mut self, keys: &[(&str, &str, f64)], y: f64) {
        let mut x = 0.0;
        for (key, name, units) in keys {
            self.named(key, name, x, y, *units);
            x += self.px(*units) + self.gap;
        }
    }
    /// `buildAnsiLayout` and `buildIsoLayout`.
    fn full(&mut self, iso: bool) {
        let y = [0, 1, 2, 3, 4, 5].map(|r| self.uy(r));
        self.named("escape", "", 0.0, y[0], 1.0);
        self.row("f1 f2 f3 f4", self.ux(2.0), y[0]);
        self.row("f5 f6 f7 f8", self.ux(6.5), y[0]);
        self.row("f9 f10 f11 f12", self.ux(11.0), y[0]);
        self.row("print.screen scroll.lock pause", self.ux(15.5), y[0]);

        self.row("grave.accent 1 2 3 4 5 6 7 8 9 0 minus equal", 0.0, y[1]);
        self.named("backspace", "", self.ux(13.0), y[1], 2.0);
        self.row("insert home page.up", self.ux(15.5), y[1]);

        self.named("tab", "", 0.0, y[2], 1.5);
        let tab = self.px(1.5) + self.gap;
        self.row("q w e r t y u i o p left.bracket right.bracket", tab, y[2]);
        if !iso {
            self.named("backslash", "", tab + self.ux(12.0), y[2], 1.5);
        }
        self.row("delete end page.down", self.ux(15.5), y[2]);

        self.named("caps.lock", "", 0.0, y[3], 1.75);
        let caps = self.px(1.75) + self.gap;
        self.row("a s d f g h j k l semicolon apostrophe", caps, y[3]);
        if iso {
            self.named("backslash", "", caps + self.ux(11.0), y[3], 1.0);
            let (top, width) = (tab + self.ux(12.0), self.px(1.25));
            let at = [top + self.px(1.5) - width, y[2], width, self.px(2.0)];
            let mut enter = Key::make(Source::Bind(Keybind::key("key.keyboard.enter")), "", at);
            enter.top_bar = Some(top);
            self.keys.push(enter);
        } else {
            self.named("enter", "", caps + self.ux(11.0), y[3], 2.25);
        }

        let shift = if iso { 1.25 } else { 2.25 };
        self.named("left.shift", "", 0.0, y[4], shift);
        let mut x = self.px(shift) + self.gap;
        if iso {
            self.named("world.1", "", x, y[4], 1.0);
            x += self.ux(1.0);
        }
        self.row("z x c v b n m comma period slash", x, y[4]);
        self.named("right.shift", "", x + self.ux(10.0), y[4], 2.75);
        self.named("up", "", self.ux(16.5), y[4], 1.0);

        let alt = if iso { "AltGr" } else { "" };
        self.run(
            &[
                ("left.control", "", 1.25),
                ("left.win", "", 1.25),
                ("left.alt", "", 1.25),
                ("space", "", 6.25),
                ("right.alt", alt, 1.25),
                ("right.win", "", 1.25),
                ("menu", "Menu", 1.25),
                ("right.control", "", 1.25),
            ],
            y[5],
        );
        self.row("left down right", self.ux(15.5), y[5]);
    }
}

fn short_name(name: &str) -> String {
    let short = match &*name.to_uppercase() {
        "LEFT SHIFT" | "LSHIFT" => "LSh",
        "RIGHT SHIFT" | "RSHIFT" => "RSh",
        "LEFT CONTROL" | "LCTRL" => "LCtrl",
        "RIGHT CONTROL" | "RCTRL" => "RCtrl",
        "LEFT ALT" | "LALT" => "LAlt",
        "RIGHT ALT" | "RALT" => "RAlt",
        "LEFT SUPER" => "LSup",
        "RIGHT SUPER" => "RSup",
        "GRAVE ACCENT" => "`",
        "COMMA" => ",",
        "DOT" | "PERIOD" => ".",
        "SLASH" => "/",
        "APOSTROPHE" => "'",
        "BACKSPACE" => "BS",
        "ENTER" => "Ent",
        "SCROLL" | "SCROLL LOCK" => "ScrL",
        "PRINT" | "PRTSC" | "PRINT SCREEN" => "PrtS",
        "PAUSE" => "Paus",
        "PAGEUP" | "PAGE UP" | "PGUP" => "PgUp",
        "PAGEDOWN" | "PAGE DOWN" | "PGDN" => "PgDn",
        "INSERT" | "INS" => "Ins",
        "DELETE" | "DEL" => "Del",
        "HOME" => "Home",
        "END" => "End",
        "ARROW UP" | "UP" => "Up",
        "ARROW DOWN" | "DOWN" => "Dn",
        "ARROW LEFT" | "LEFT" => "Lt",
        "ARROW RIGHT" | "RIGHT" => "Rt",
        "WORLD 1" => "#",
        "WORLD 2" => "\\",
        "UNKNOWN" => "?",
        _ => name,
    };
    short.to_owned()
}

/// The keys shown and the least x and y among them.
type Shown = Rc<(RefCell<Vec<Rc<Key>>>, Cell<[f64; 2]>)>;

struct Keyboard {
    set: Rc<Set>,
    place: Rc<Place>,
    shown: Shown,
}

/// `onPresetChanged`.
fn choose_keys(set: &Set, shown: &Shown) {
    let mut l = Layout { gap: set.spacing.get() * 2.0, keys: Vec::new() };
    let (one, two) = (l.ux(1.0), l.ux(2.0));
    match set.preset.get() {
        Preset::Movement => {
            l.option("key.forward", "", one, 0.0, 1.0);
            l.option("key.left", "", 0.0, one, 1.0);
            l.option("key.back", "", one, one, 1.0);
            l.option("key.right", "", two, one, 1.0);
            l.option("key.sneak", "", 0.0, two, 1.0);
            l.option("key.jump", "", one, two, 2.0);
        }
        Preset::Clicks => {
            l.option("key.attack", "LMB", 0.0, 0.0, 1.0);
            l.option("key.use", "RMB", one, 0.0, 1.0);
        }
        Preset::Actions => {
            l.option("key.drop", "", 0.0, 0.0, 1.0);
            l.option("key.swapOffhand", "", one, 0.0, 1.0);
            l.option("key.inventory", "", two, 0.0, 1.0);
        }
        Preset::Hotbar => {
            for i in 0..9 {
                l.option(&format!("key.hotbar.{}", i + 1), "", l.ux(i as f64), 0.0, 1.0);
            }
        }
        Preset::Keyboard => l.full(set.keyboard_layout.get() == KeyboardLayout::ISO),
        Preset::Custom => {
            *shown.0.borrow_mut() = set.custom_keys.with(|k| k.0.clone());
            return;
        }
    }
    let cps = set.show_cps.get();
    l.keys.iter().for_each(|k| k.show_cps.set(cps));
    *shown.0.borrow_mut() = l.keys.into_iter().map(Rc::new).collect();
}

fn calculate_size(set: &Set, shown: &Shown, place: &Place) {
    let keys = shown.0.borrow();
    if keys.is_empty() {
        return place.set_size(0.0, 0.0);
    }
    let (mut min, mut max) = ([0.0_f64; 2], [0.0_f64; 2]);
    for k in keys.iter() {
        let (x, y) = (k.x.get(), k.y.get());
        min = [min[0].min(x), min[1].min(y)];
        max = [max[0].max(x + k.width.get()), max[1].max(y + k.height.get())];
    }
    shown.1.set(min);
    let s = set.scale.get();
    place.set_size((max[0] - min[0]) * s, (max[1] - min[1]) * s);
}

impl Keyboard {
    fn faded(&self, mut c: Color) -> Color {
        c.a = (c.a as f64 * self.set.opacity.get()) as i32;
        c
    }
    fn key_color(&self, r: &HudRenderer, key: &Key) -> Color {
        let (pressed, unpressed) = (self.set.pressed_color.get(), self.set.unpressed_color.get());
        let down = key.pressed.get();
        if !self.set.color_fade.get() {
            return self.faded(if down { pressed } else { unpressed });
        }
        let step = (r.ticks as f64 / 20.0 / self.set.fade_time.get()) as f32 * if down { 1.0 } else { -1.0 };
        let delta = (key.delta.get() + step).clamp(0.0, 1.0);
        key.delta.set(delta);
        if delta == if down { 1.0 } else { 0.0 } {
            return self.faded(if down { pressed } else { unpressed });
        }
        let (a, b) = (rgb_to_hsb(unpressed), rgb_to_hsb(pressed));
        let [h, s, v] = [0, 1, 2].map(|i| a[i] + delta * (b[i] - a[i]));
        let [red, green, blue] = hsb_to_rgb(h, s, v);
        // from the pressed colour's alpha to the other, the way Java has it
        let alpha = pressed.a + (delta * (unpressed.a - pressed.a) as f32).floor() as i32;
        self.faded(Color::rgba(red, green, blue, alpha))
    }
    #[allow(clippy::too_many_arguments)]
    fn text_line(&self, r: &mut HudRenderer, text: &str, width: f64, x: f64, y: f64, w: f64, scale: f64, c: Color) {
        let padding = 2.0 * self.set.scale.get();
        let x = match self.set.alignment.get() {
            Align::Left => x + padding,
            Align::Center => x + (w - width) / 2.0,
            Align::Right => x + w - padding - width,
        };
        r.text(text, x, y, c, false, scale);
    }
    /// `IsoEnterKey.render`.
    fn iso_enter(&self, r: &mut HudRenderer, key: &Key, [x, y, w, h]: [f64; 4], top_x: f64, s: f64) {
        let u = UNIT * s;
        let color = self.key_color(r, key);
        let left = x + w - top_x - w;
        if left > 0.0 {
            r.quad(top_x, y, left, u, color);
        }
        r.quad(x, y, w, u, color);
        r.quad(x, y + u, w, h - u, color);
        if self.set.border.get() {
            let (c, bw) = (self.faded(self.set.border_color.get()), self.set.border_width.get());
            let full = left + w;
            r.quad(top_x, y, full, bw, c);
            r.quad(top_x, y, bw, u, c);
            r.quad(top_x + full - bw, y, bw, h, c);
            r.quad(x, y + h - bw, w, bw, c);
            r.quad(x, y + u, bw, h - u, c);
            if left > 0.0 {
                r.quad(top_x, y + u - bw, left, bw, c);
            }
        }
        let text = key.label();
        let (free_w, free_h) = (w - 4.0 * s, h - 4.0 * s);
        let (th, tw) = (r.text_height(false, r.default_scale()), r.text_width(&text, false, r.default_scale()));
        let by_width = if tw > free_w { free_w / tw } else { 1.0 };
        let by_height = if th > free_h * 0.6 { free_h * 0.6 / th } else { 1.0 };
        let scale = by_width.min(by_height);
        let c = self.faded(self.set.text_color.get());
        self.text_line(r, &text, tw, x, y + (h - th * scale) / 2.0, w, scale, c);
    }
}

impl Behaviour for Keyboard {
    fn render(&mut self, r: &mut HudRenderer) {
        WANTED.set(true);
        let keys = self.shown.0.borrow().clone();
        if keys.is_empty() {
            choose_keys(&self.set, &self.shown);
            return calculate_size(&self.set, &self.shown, &self.place);
        }
        let [left, top, w, h] = self.place.rect();
        if self.set.background.get() {
            r.quad(left, top, w, h, self.faded(self.set.background_color.get()));
        }
        let s = self.set.scale.get();
        let min = self.shown.1.get();
        let gui = bound(OPEN_GUI);
        for key in &keys {
            // the key that opens the GUI is used up before it gets here
            if key.bound() == gui && key.pressed.get() != r.host.is_key_down(&gui) {
                key.update(if key.pressed.get() { KeyAction::Release } else { KeyAction::Press });
            }
            let x = left + (key.x.get() - min[0]) * s;
            let y = top + (key.y.get() - min[1]) * s;
            let (w, h) = (key.width.get() * s, key.height.get() * s);
            if let Some(top_bar) = key.top_bar {
                self.iso_enter(r, key, [x, y, w, h], left + (top_bar - min[0]) * s, s);
                continue;
            }
            let color = self.key_color(r, key);
            r.quad(x, y, w, h, color);
            if self.set.border.get() {
                let (c, bw) = (self.faded(self.set.border_color.get()), self.set.border_width.get());
                r.quad(x, y, w, bw, c);
                r.quad(x, y + h - bw, w, bw, c);
                r.quad(x, y, bw, h, c);
                r.quad(x + w - bw, y, bw, h, c);
            }
            let c = self.faded(self.set.text_color.get());
            let mut lines = vec![key.label()];
            if key.show_cps.get() {
                lines.push(format!("{} CPS", key.cps()));
            }
            let free = w - 2.0 * s;
            let lines: Vec<_> = lines
                .into_iter()
                .map(|t| {
                    let scale = (free / r.text_width(&t, false, 1.0)).min(1.0);
                    let (width, height) = (r.text_width(&t, false, scale), r.text_height(false, scale));
                    (t, scale, width, height)
                })
                .collect();
            let mut at = y + (h - lines.iter().map(|l| l.3).sum::<f64>()) / 2.0;
            for (text, scale, width, height) in &lines {
                self.text_line(r, text, *width, x, at, w, *scale, c);
                at += height;
            }
        }
    }
    fn key(&mut self, key: &str, action: KeyAction) {
        for k in self.shown.0.borrow().iter().filter(|k| k.bound() == key) {
            k.update(action);
        }
    }
}

fn create(settings: &Settings, place: &Rc<Place>) -> Box<dyn Behaviour> {
    let (calc, changed) = (Late::default(), Late::default());
    let set = Rc::new(set(settings, &calc, &changed));
    let shown = Shown::default();
    let size = {
        let (set, shown, place) = (Rc::downgrade(&set), shown.clone(), place.clone());
        move || {
            if let Some(set) = set.upgrade() {
                calculate_size(&set, &shown, &place);
            }
        }
    };
    let (weak, keys, resize) = (Rc::downgrade(&set), shown.clone(), size.clone());
    changed.set(move || {
        if let Some(set) = weak.upgrade() {
            choose_keys(&set, &keys);
            resize();
        }
    });
    calc.set(size);
    changed.call();
    Box::new(Keyboard { set, place: place.clone(), shown })
}

pub fn info() -> Info {
    Info::new("keyboard", "Displays pressed keys.", create)
}
