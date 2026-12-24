//! The leaf widgets: `gui.widgets` as `gui.themes.meteor.widgets` draws them.
use super::render::Renderer;
use super::theme::{Col, Theme};
use super::widget::*;
use crate::settings::Keybind;

/// `MeteorWidget.renderBackground`.
pub fn background(th: &Theme, r: &mut Renderer, b: &Base, pressed: bool) {
    let s = th.s(2.0);
    let (x, y, w, h) = (b.x, b.y, b.w, b.h);
    r.rounded(x + s, y + s, w - s * 2.0, h - s * 2.0, th.background.get(pressed, b.mouse_over), th.round() - s, true);
    r.rounded_outline(x, y, w, h, th.outline.get(pressed, b.mouse_over), th.round(), s);
}

fn step(v: &mut f64, up: bool, amount: f64) {
    *v = (*v + if up { amount } else { -amount }).clamp(0.0, 1.0);
}

// ---------------------------------------------------------------- labels

#[derive(Clone, Copy, PartialEq)]
pub enum Tint {
    Text,
    Secondary,
    Title,
    Fixed(Col),
}

pub struct Label {
    pub base: Base,
    pub text: Box<dyn Fn() -> String>,
    pub title: bool,
    pub tint: Tint,
    /// `WPressable.action`
    action: Option<Box<dyn Fn(&mut Cx, i32)>>,
    pressed: bool,
}
pub fn label(text: impl Into<String>) -> Label {
    let text = text.into();
    Label { base: Base::default(), text: Box::new(move || text.clone()), title: false, tint: Tint::Text, action: None, pressed: false }
}
impl Label {
    pub fn action(mut self, f: impl Fn(&mut Cx, i32) + 'static) -> Self {
        self.action = Some(Box::new(f));
        self
    }
    pub fn title(mut self) -> Self {
        self.title = true;
        self.tint = Tint::Title;
        self
    }
    pub fn secondary(mut self) -> Self {
        self.tint = Tint::Secondary;
        self
    }
    pub fn color(mut self, c: Col) -> Self {
        self.tint = Tint::Fixed(c);
        self
    }
    pub fn tooltip(mut self, t: impl Into<String>) -> Self {
        self.base.tooltip = Some(t.into());
        self
    }
}
impl Widget for Label {
    base_impl!();
    fn on_pressed(&mut self, _: &mut Cx, e: &Ev, used: bool) -> bool {
        self.pressed |= self.action.is_some() && self.base.mouse_over && (e.button == 0 || e.button == 1) && !used;
        self.pressed
    }
    fn on_released(&mut self, cx: &mut Cx, e: &Ev) -> bool {
        if let Some(action) = self.action.as_ref().filter(|_| std::mem::take(&mut self.pressed)) {
            action(cx, e.button);
        }
        false
    }
    fn size(&mut self, th: &Theme) {
        self.base.w = th.text_width(&(self.text)(), self.title);
        self.base.h = th.text_height(self.title);
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        let c = match self.tint {
            Tint::Text => cx.th.text.get(),
            Tint::Secondary => cx.th.text_secondary.get(),
            Tint::Title => cx.th.title_text.get(),
            Tint::Fixed(c) => c,
        };
        r.text(&cx.th, &(self.text)(), self.base.x, self.base.y, c, self.title);
    }
}

/// `WMultiLabel`.
pub struct MultiLabel {
    pub base: Base,
    text: String,
    max_width: f64,
    lines: Vec<String>,
}
pub fn multi_label(text: impl Into<String>, max_width: f64) -> MultiLabel {
    MultiLabel { base: Base::default(), text: text.into(), max_width, lines: Vec::new() }
}
impl Widget for MultiLabel {
    base_impl!();
    fn size(&mut self, th: &Theme) {
        let max = th.s(self.max_width);
        self.lines.clear();
        let mut widest = 0.0f64;
        for para in self.text.split('\n') {
            let mut line = String::new();
            for word in para.split(' ') {
                let joined = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
                if !line.is_empty() && th.text_width(&joined, false) > max {
                    widest = widest.max(th.text_width(&line, false));
                    self.lines.push(std::mem::replace(&mut line, word.to_owned()));
                } else {
                    line = joined;
                }
            }
            widest = widest.max(th.text_width(&line, false));
            self.lines.push(line);
        }
        self.base.w = widest;
        self.base.h = th.text_height(false) * self.lines.len() as f64;
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        let h = cx.th.text_height(false);
        for (i, l) in self.lines.iter().enumerate() {
            r.text(&cx.th, l, self.base.x, self.base.y + h * i as f64, cx.th.text.get(), false);
        }
    }
}

// ---------------------------------------------------------------- pressables

type Press = Box<dyn FnMut(&mut Cx, i32)>;

pub enum Face {
    Text(Box<dyn Fn() -> String>),
    Texture(&'static str),
}

pub struct Button {
    pub base: Base,
    pub face: Face,
    pressed: bool,
    pub action: Press,
    /// `WidgetScreen.enterAction`: releasing Enter presses it too.
    pub enter: bool,
}
pub fn button(text: impl Into<String>, action: impl FnMut(&mut Cx, i32) + 'static) -> Button {
    let text = text.into();
    let face = Face::Text(Box::new(move || text.clone()));
    Button { base: Base::default(), face, pressed: false, action: Box::new(action), enter: false }
}
pub fn icon_button(texture: &'static str, tooltip: &str, action: impl FnMut(&mut Cx, i32) + 'static) -> Button {
    let mut b = Button { base: Base::default(), face: Face::Texture(texture), pressed: false, action: Box::new(action), enter: false };
    b.base.instant = true;
    if !tooltip.is_empty() {
        b.base.tooltip = Some(tooltip.to_owned());
    }
    b
}

macro_rules! pressable {
    () => {
        fn on_pressed(&mut self, _: &mut Cx, e: &Ev, used: bool) -> bool {
            if self.base.mouse_over && (e.button == 0 || e.button == 1) && !used {
                self.pressed = true;
            }
            self.pressed
        }
    };
}

impl Widget for Button {
    base_impl!();
    pressable!();
    fn size(&mut self, th: &Theme) {
        let pad = th.pad();
        let inner = match &self.face {
            Face::Text(t) => th.text_width(&t(), false),
            Face::Texture(_) => th.text_height(false),
        };
        self.base.w = pad + inner + pad;
        self.base.h = pad + th.text_height(false) + pad;
    }
    fn on_released(&mut self, cx: &mut Cx, e: &Ev) -> bool {
        if std::mem::take(&mut self.pressed) {
            (self.action)(cx, e.button);
        }
        false
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        let th = cx.th.clone();
        background(&th, r, &self.base, self.pressed);
        let (b, pad) = (&self.base, th.pad());
        match &self.face {
            Face::Text(t) => {
                let t = t();
                r.text(&th, &t, b.x + b.w / 2.0 - th.text_width(&t, false) / 2.0, b.y + pad, th.text.get(), false);
            }
            Face::Texture(name) => {
                let s = th.text_height(false);
                r.texture(name, b.x + b.w / 2.0 - s / 2.0, b.y + pad, s, s, th.text.get());
            }
        }
    }
}

fn square(th: &Theme) -> f64 {
    th.pad() + th.text_height(false) + th.pad()
}

pub struct Checkbox {
    pub base: Base,
    get: Box<dyn Fn() -> bool>,
    set: Box<dyn FnMut(&mut Cx, bool)>,
    pressed: bool,
    anim: Option<f64>,
}
pub fn checkbox(get: impl Fn() -> bool + 'static, set: impl FnMut(&mut Cx, bool) + 'static) -> Checkbox {
    Checkbox { base: Base::default(), get: Box::new(get), set: Box::new(set), pressed: false, anim: None }
}
impl Widget for Checkbox {
    base_impl!();
    pressable!();
    fn size(&mut self, th: &Theme) {
        (self.base.w, self.base.h) = (square(th), square(th));
    }
    fn on_released(&mut self, cx: &mut Cx, _: &Ev) -> bool {
        if std::mem::take(&mut self.pressed) {
            let v = !(self.get)();
            (self.set)(cx, v);
        }
        false
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, _: [f64; 2], delta: f64) {
        let th = cx.th.clone();
        let on = (self.get)();
        let anim = self.anim.get_or_insert(if on { 1.0 } else { 0.0 });
        step(anim, on, delta * 14.0);
        background(&th, r, &self.base, self.pressed);
        if *anim > 0.0 {
            let b = &self.base;
            let cs = (b.w - th.s(2.0)) / 1.75 * *anim;
            r.rounded(b.x + (b.w - cs) / 2.0, b.y + (b.h - cs) / 2.0, cs, cs, th.checkbox.get(), th.round(), true);
        }
    }
}

/// `WPlus` / `WMinus`.
pub struct PlusMinus {
    pub base: Base,
    /// `WidgetScreen.enterAction`, as [`Button::enter`].
    pub enter: bool,
    plus: bool,
    pressed: bool,
    pub action: Press,
}
pub fn plus(action: impl FnMut(&mut Cx, i32) + 'static) -> PlusMinus {
    PlusMinus { base: Base::default(), enter: false, plus: true, pressed: false, action: Box::new(action) }
}
pub fn minus(action: impl FnMut(&mut Cx, i32) + 'static) -> PlusMinus {
    PlusMinus { base: Base::default(), enter: false, plus: false, pressed: false, action: Box::new(action) }
}
impl Widget for PlusMinus {
    base_impl!();
    pressable!();
    fn size(&mut self, th: &Theme) {
        (self.base.w, self.base.h) = (square(th), square(th));
    }
    fn on_released(&mut self, cx: &mut Cx, e: &Ev) -> bool {
        if std::mem::take(&mut self.pressed) {
            (self.action)(cx, e.button);
        }
        false
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        let th = cx.th.clone();
        background(&th, r, &self.base, self.pressed);
        let (b, pad, s) = (&self.base, th.pad(), th.s(3.0));
        let c = if self.plus { th.plus.get() } else { th.minus.get() };
        r.quad(b.x + pad, b.y + b.h / 2.0 - s / 2.0, b.w - pad * 2.0, s, c);
        if self.plus {
            r.quad(b.x + b.w / 2.0 - s / 2.0, b.y + pad, s, b.h - pad * 2.0, c);
        }
    }
}

pub struct Favorite {
    pub base: Base,
    get: Box<dyn Fn() -> bool>,
    set: Box<dyn FnMut(&mut Cx, bool)>,
    pressed: bool,
}
pub fn favorite(get: impl Fn() -> bool + 'static, set: impl FnMut(&mut Cx, bool) + 'static) -> Favorite {
    Favorite { base: Base::default(), get: Box::new(get), set: Box::new(set), pressed: false }
}
impl Widget for Favorite {
    base_impl!();
    pressable!();
    fn size(&mut self, th: &Theme) {
        (self.base.w, self.base.h) = (square(th), square(th));
    }
    fn on_released(&mut self, cx: &mut Cx, _: &Ev) -> bool {
        if std::mem::take(&mut self.pressed) {
            let v = !(self.get)();
            (self.set)(cx, v);
        }
        false
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        let th = cx.th.clone();
        let (b, pad) = (&self.base, th.pad());
        let name = if (self.get)() { "favorite_yes" } else { "favorite_no" };
        r.texture(name, b.x + pad, b.y + pad, b.w - pad * 2.0, b.h - pad * 2.0, th.favorite.get());
    }
}

/// `WConfirmedMinus` and `WConfirmedButton`: the second click does it.
pub struct Confirmed {
    pub base: Base,
    /// `None` draws the minus.
    text: Option<(&'static str, &'static str)>,
    pressed: bool,
    once: bool,
    action: Box<dyn FnMut(&mut Cx)>,
}
pub fn confirmed_minus(action: impl FnMut(&mut Cx) + 'static) -> Confirmed {
    Confirmed { base: Base::default(), text: None, pressed: false, once: false, action: Box::new(action) }
}
pub fn confirmed_button(text: &'static str, confirm: &'static str, action: impl FnMut(&mut Cx) + 'static) -> Confirmed {
    Confirmed { base: Base::default(), text: Some((text, confirm)), pressed: false, once: false, action: Box::new(action) }
}
impl Confirmed {
    fn label(&self) -> Option<&'static str> {
        self.text.map(|(t, c)| if self.once { c } else { t })
    }
}
impl Widget for Confirmed {
    base_impl!();
    fn size(&mut self, th: &Theme) {
        let w = self.label().map_or(th.text_height(false), |t| th.text_width(t, false));
        self.base.w = th.pad() + w + th.pad();
        self.base.h = square(th);
    }
    fn on_pressed(&mut self, cx: &mut Cx, e: &Ev, used: bool) -> bool {
        if self.base.mouse_over && (e.button == 0 || e.button == 1) && !used {
            self.pressed = true;
        }
        if !self.pressed {
            self.once = false;
            cx.dirty = true;
        }
        self.pressed
    }
    fn on_released(&mut self, cx: &mut Cx, _: &Ev) -> bool {
        if self.pressed && self.once {
            (self.action)(cx);
            self.pressed = false;
        }
        self.once = std::mem::take(&mut self.pressed);
        cx.dirty = true;
        false
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        let th = cx.th.clone();
        let pad = th.pad();
        match self.label() {
            Some(t) => {
                let b = &self.base;
                let back = th.background.get(self.pressed, b.mouse_over);
                let (fg, bg) = if self.once { (back, th.text.get()) } else { (th.text.get(), back) };
                let s = th.s(2.0);
                let o = th.outline.get(self.pressed, b.mouse_over);
                r.rounded(b.x + s, b.y + s, b.w - s * 2.0, b.h - s * 2.0, bg, th.round() - s, true);
                r.rounded_outline(b.x, b.y, b.w, b.h, o, th.round(), s);
                r.text(&th, t, b.x + b.w / 2.0 - th.text_width(t, false) / 2.0, b.y + pad, fg, false);
            }
            None => {
                let b = &self.base;
                let back = th.background.get(self.pressed, b.mouse_over);
                let (fg, bg) = if self.once { (back, th.minus.get()) } else { (th.minus.get(), back) };
                let s = th.s(2.0);
                r.quad(b.x + s, b.y + s, b.w - s * 2.0, b.h - s * 2.0, bg);
                let o = th.outline.get(self.pressed, b.mouse_over);
                r.quad(b.x, b.y, b.w, s, o);
                r.quad(b.x, b.y + b.h - s, b.w, s, o);
                r.quad(b.x, b.y + s, s, b.h - s * 2.0, o);
                r.quad(b.x + b.w - s, b.y + s, s, b.h - s * 2.0, o);
                let t = th.s(3.0);
                r.quad(b.x + pad, b.y + b.h / 2.0 - t / 2.0, b.w - pad * 2.0, t, fg);
            }
        }
    }
}

/// `WTexture` of a player's head.
pub struct Head {
    pub base: Base,
    uuid: u128,
}
pub fn head(id: Option<&str>) -> Head {
    // a friend without an id shows Steve: the default skin an id of 15 picks
    Head { base: Base::default(), uuid: id.and_then(|i| u128::from_str_radix(i, 16).ok()).unwrap_or(15) }
}
impl Widget for Head {
    base_impl!();
    fn size(&mut self, th: &Theme) {
        (self.base.w, self.base.h) = (th.s(32.0), th.s(32.0));
    }
    fn draw(&mut self, _: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        r.head(self.uuid, self.base.x, self.base.y, self.base.w);
    }
}

// ---------------------------------------------------------------- decoration

/// `WHorizontalSeparator` / `WVerticalSeparator`.
pub struct Separator {
    pub base: Base,
    text: String,
    vertical: bool,
}
pub fn separator(text: impl Into<String>) -> Separator {
    Separator { base: Base::default(), text: text.into(), vertical: false }
}
pub fn vseparator() -> Separator {
    Separator { base: Base::default(), text: String::new(), vertical: true }
}
impl Widget for Separator {
    base_impl!();
    fn size(&mut self, th: &Theme) {
        self.base.w = if self.vertical { th.s(3.0) } else { 1.0 };
        self.base.h = if self.vertical {
            1.0
        } else if self.text.is_empty() {
            th.s(3.0)
        } else {
            th.text_height(false)
        };
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        let th = cx.th.clone();
        let (x, y, w, h) = (self.base.x, self.base.y, self.base.w, self.base.h);
        let (e, c) = (th.separator_edges.get(), th.separator_center.get());
        let one = th.s(1.0);
        if self.vertical {
            let half = (h / 2.0).round();
            let x = x + (w / 2.0).round();
            r.quad4(x, y, one, half, [e, e, c, c]);
            r.quad4(x, y + half, one, h - half, [c, c, e, e]);
        } else if self.text.is_empty() {
            let half = (w / 2.0).round();
            r.quad4(x, y + th.s(1.0), half, one, [e, c, c, e]);
            r.quad4(x + half, y + th.s(1.0), w - half, one, [c, e, e, c]);
        } else {
            let tw = th.text_width(&self.text, false);
            let start = (w / 2.0 - tw / 2.0 - th.s(2.0)).round();
            let end = start + th.s(2.0) + tw + th.s(2.0);
            let mid = y + (h / 2.0).round();
            r.quad4(x, mid, start, one, [e, c, c, e]);
            r.text(&th, &self.text, x + start + th.s(2.0), y, th.separator_text.get(), false);
            r.quad4(x + end, mid, w - end, one, [c, e, e, c]);
        }
    }
}

/// `WQuad`: a colour swatch.
pub struct Quad {
    pub base: Base,
    get: Box<dyn Fn() -> Col>,
}
pub fn quad(get: impl Fn() -> Col + 'static) -> Quad {
    Quad { base: Base::default(), get: Box::new(get) }
}
impl Widget for Quad {
    base_impl!();
    fn size(&mut self, th: &Theme) {
        (self.base.w, self.base.h) = (th.s(32.0), th.s(32.0));
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        r.rounded(self.base.x, self.base.y, self.base.w, self.base.h, (self.get)(), cx.th.round(), true);
    }
}

/// `WItem`.
pub struct Item {
    pub base: Base,
    id: Box<dyn Fn() -> String>,
}
pub fn item(id: impl Into<String>) -> Item {
    let id = id.into();
    Item { base: Base::default(), id: Box::new(move || id.clone()) }
}
impl Widget for Item {
    base_impl!();
    fn size(&mut self, th: &Theme) {
        (self.base.w, self.base.h) = (th.s(32.0), th.s(32.0));
    }
    fn draw(&mut self, _: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        let id = (self.id)();
        if id != "minecraft:air" {
            r.item(&id, self.base.x, self.base.y, self.base.w);
        }
    }
}

// ---------------------------------------------------------------- slider

pub struct Slider {
    pub base: Base,
    min: f64,
    max: f64,
    get: Box<dyn Fn() -> f64>,
    set: Box<dyn FnMut(&mut Cx, f64)>,
    release: Box<dyn FnMut(&mut Cx)>,
    /// Scrolling steps by 1 (integers) or 0.05.
    step: f64,
    value: f64,
    seen: f64,
    dragging: bool,
    handle_over: bool,
    /// Where the handle was when the mouse came over it: scrolling works until it leaves that place.
    ghost: [f64; 3],
    ghost_over: bool,
    start: f64,
}
/// `WSlider`. `set` runs on every change, `release` when a drag that changed the value ends.
pub fn slider(
    min: f64,
    max: f64,
    step: f64,
    get: impl Fn() -> f64 + 'static,
    set: impl FnMut(&mut Cx, f64) + 'static,
    release: impl FnMut(&mut Cx) + 'static,
) -> Slider {
    let seen = get();
    Slider {
        base: Base::default(),
        min,
        max,
        get: Box::new(get),
        set: Box::new(set),
        release: Box::new(release),
        step,
        value: seen.max(min).min(max),
        seen,
        dragging: false,
        handle_over: false,
        ghost: [0.0; 3],
        ghost_over: false,
        start: 0.0,
    }
}
impl Slider {
    fn handle(&self) -> f64 {
        self.base.h
    }
    fn value_width(&self) -> f64 {
        (self.value - self.min) / (self.max - self.min) * (self.base.w - self.handle())
    }
    /// `set(value)` from outside.
    fn sync(&mut self) {
        let v = (self.get)();
        if v != self.seen {
            self.seen = v;
            self.value = v.max(self.min).min(self.max);
        }
    }
    fn put(&mut self, cx: &mut Cx, v: f64) {
        self.value = v.max(self.min).min(self.max);
        (self.set)(cx, self.value);
        self.seen = (self.get)();
    }
    fn at(&self, width: f64) -> f64 {
        width / (self.base.w - self.handle()) * (self.max - self.min) + self.min
    }
}
impl Widget for Slider {
    base_impl!();
    fn size(&mut self, th: &Theme) {
        (self.base.w, self.base.h) = (th.text_height(false), th.text_height(false));
    }
    fn on_pressed(&mut self, cx: &mut Cx, e: &Ev, used: bool) -> bool {
        if self.base.mouse_over && !used && !super::doubled() {
            self.sync();
            self.start = self.value;
            let v = self.at(e.x - (self.base.x + self.handle() / 2.0));
            self.put(cx, v);
            self.dragging = true;
            return true;
        }
        false
    }
    fn mouse_moved(&mut self, cx: &mut Cx, mouse: [f64; 2], last: [f64; 2]) {
        self.sync();
        let [mx, my] = mouse;
        let (s, h, bx, y) = (self.handle(), self.base.h, self.base.x, self.base.y);
        let width = self.value_width();
        let x = bx + s / 2.0 + width - h / 2.0;
        self.handle_over = mx >= x && mx <= x + h && my >= y && my <= y + h;
        if !self.ghost_over {
            self.ghost = [x, y, h];
            self.ghost_over = self.handle_over;
        } else {
            let [gx, gy, gh] = self.ghost;
            self.ghost_over = mx >= gx && mx <= gx + gh && my >= gy && my <= gy + gh;
        }
        let (from, to) = (bx + s / 2.0, bx + s / 2.0 + self.base.w - s);
        let over_x = mx >= from && mx <= to;
        self.base.mouse_over = over_x && my >= y && my <= y + h;
        if !self.dragging || mouse == last {
            return;
        }
        if over_x {
            let v = self.at((width + mx - last[0]).max(0.0).min(self.base.w - s));
            self.put(cx, v);
        } else if self.value > self.min && mx < from {
            self.put(cx, self.min);
        } else if self.value < self.max && mx > to {
            self.put(cx, self.max);
        }
    }
    fn holds(&mut self) -> bool {
        self.dragging
    }
    fn on_released(&mut self, cx: &mut Cx, _: &Ev) -> bool {
        if !self.dragging {
            return false;
        }
        if self.value != self.start {
            (self.release)(cx);
            self.seen = (self.get)();
        }
        self.dragging = false;
        true
    }
    fn scrolled(&mut self, cx: &mut Cx, amount: f64) -> bool {
        if !self.ghost_over && self.handle_over {
            self.ghost_over = true;
        }
        if self.ghost_over {
            self.sync();
            self.put(cx, self.value + self.step * amount);
            return true;
        }
        false
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        self.sync();
        let th = cx.th.clone();
        let (b, hs, vw, s) = (&self.base, self.handle(), self.value_width(), th.s(3.0));
        let y = b.y + b.h / 2.0 - s / 2.0;
        r.quad(b.x + hs / 2.0, y, vw, s, th.slider_left.get());
        r.quad(b.x + hs / 2.0 + vw, y, b.w - vw - hs, s, th.slider_right.get());
        r.texture("circle", b.x + vw, b.y, hs, hs, th.slider_handle.get(self.dragging, self.handle_over));
    }
}

// ---------------------------------------------------------------- dropdown

pub struct Dropdown {
    pub base: Base,
    values: Vec<String>,
    get: Box<dyn Fn() -> usize>,
    set: Box<dyn FnMut(&mut Cx, usize)>,
    pressed: bool,
    expanded: bool,
    anim: f64,
    value_width: f64,
    /// The mouse is over the open list; the value held down.
    root_over: bool,
    held: Option<usize>,
}
pub fn dropdown(values: Vec<String>, get: impl Fn() -> usize + 'static, set: impl FnMut(&mut Cx, usize) + 'static) -> Dropdown {
    Dropdown { base: Base::default(), values, get: Box::new(get), set: Box::new(set), pressed: false, expanded: false, anim: 0.0, value_width: 0.0, root_over: false, held: None }
}
impl Dropdown {
    /// The rows of the list below the box.
    fn row(&self, th: &Theme, i: usize) -> Base {
        let h = square(th).round();
        let s = th.s(2.0);
        let mut b = Base { x: (self.base.x + s).round(), y: self.base.y + self.base.h + h * i as f64, ..Base::default() };
        (b.w, b.h) = (self.base.w - s * 2.0, h);
        b
    }
    fn list_height(&self, th: &Theme) -> f64 {
        (square(th).round() * self.values.len() as f64 + th.s(2.0)).round()
    }
}
impl Widget for Dropdown {
    base_impl!();
    fn size(&mut self, th: &Theme) {
        self.value_width = self.values.iter().map(|v| th.text_width(v, false)).fold(0.0, f64::max);
        let (pad, t) = (th.pad(), th.text_height(false));
        self.base.w = pad + self.value_width + pad + t + pad;
        self.base.h = pad + t + pad;
    }
    fn holds(&mut self) -> bool {
        self.expanded
    }
    fn mouse_moved(&mut self, cx: &mut Cx, mouse: [f64; 2], _: [f64; 2]) {
        self.base.mouse_over = self.base.is_over(mouse[0], mouse[1]);
        if self.expanded {
            let b = &self.base;
            let list = Base { x: b.x, y: b.y + b.h, w: b.w, h: self.list_height(&cx.th), ..Base::default() };
            self.root_over = list.is_over(mouse[0], mouse[1]);
        }
    }
    fn on_pressed(&mut self, cx: &mut Cx, e: &Ev, used: bool) -> bool {
        if used {
            return false;
        }
        if !self.base.mouse_over && !self.root_over {
            self.expanded = false;
        }
        let button = e.button == 0 || e.button == 1;
        if self.base.mouse_over && button {
            self.pressed = true;
        }
        if self.expanded && button {
            self.held = (0..self.values.len()).find(|&i| self.row(&cx.th, i).is_over(e.x, e.y));
        }
        self.pressed || (self.expanded && self.held.is_some())
    }
    fn on_released(&mut self, cx: &mut Cx, _: &Ev) -> bool {
        if std::mem::take(&mut self.pressed) {
            self.expanded = !self.expanded;
            self.root_over = false;
        }
        if let Some(i) = self.held.take().filter(|_| self.expanded) {
            self.expanded = false;
            if i != (self.get)() {
                (self.set)(cx, i);
            }
        }
        false
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, mouse: [f64; 2], delta: f64) {
        let th = cx.th.clone();
        step(&mut self.anim, self.expanded, delta * 14.0);
        background(&th, r, &self.base, self.pressed);
        let (b, pad) = (&self.base, th.pad());
        let value = self.values.get((self.get)()).cloned().unwrap_or_default();
        let tx = b.x + pad + self.value_width / 2.0 - th.text_width(&value, false) / 2.0;
        r.text(&th, &value, tx, b.y + pad, th.text.get(), false);
        let t = th.text_height(false);
        r.texture("triangle", b.x + pad + self.value_width + pad, b.y + pad, t, t, th.text.get());
        if self.anim <= 0.0 {
            return;
        }
        let rows: Vec<(Base, String)> =
            (0..self.values.len()).map(|i| (self.row(&th, i), self.values[i].clone())).collect();
        let (x, y, w, h) = (self.base.x, self.base.y + self.base.h, self.base.w, self.list_height(&th));
        if self.expanded && self.root_over {
            super::theme::disable_hover(true);
        }
        let (shown, held) = ((h * self.anim).min(cx.win[1] - y), self.held);
        r.overlay(move |r| {
            r.scissor_start(x, y, w, shown);
            for (i, (row, text)) in rows.iter().enumerate() {
                let c = th.background.get_always(held == Some(i), row.is_over(mouse[0], mouse[1]));
                r.quad(row.x, row.y, row.w, row.h, c.with_alpha((c.a as f64 * 1.5).min(255.0) as i32));
                let tx = row.x + row.w / 2.0 - th.text_width(text, false) / 2.0;
                r.text(&th, text, tx, row.y + th.pad(), th.text.get(), false);
            }
            let (o, s) = (th.outline.get(false, false), th.s(2.0));
            r.quad(x, y + h - s, w, s, o);
            r.quad(x, y, s, h - s, o);
            r.quad(x + w - s, y, s, h - s, o);
            r.scissor_end();
        });
    }
}

// ---------------------------------------------------------------- keybind

/// `WKeybind`: shows the bind; a click makes it listen for the next key or mouse button.
pub struct KeyButton {
    pub base: Base,
    get: Box<dyn Fn() -> Keybind>,
    /// `None` removes the bind (Escape).
    set: Box<dyn FnMut(&mut Cx, Option<(&str, u32)>)>,
    pressed: bool,
    pub listening: bool,
}
pub fn key_button(get: impl Fn() -> Keybind + 'static, set: impl FnMut(&mut Cx, Option<(&str, u32)>) + 'static) -> KeyButton {
    KeyButton { base: Base::default(), get: Box::new(get), set: Box::new(set), pressed: false, listening: false }
}
impl KeyButton {
    fn text(&self) -> String {
        if self.listening { "...".to_owned() } else { (self.get)().to_string() }
    }
    /// A key release or mouse press while listening.
    pub fn bind(&mut self, cx: &mut Cx, key: &str) {
        if key == "key.keyboard.escape" {
            (self.set)(cx, None);
        } else if Keybind::can_bind_to(key, cx.mods) {
            (self.set)(cx, Some((key, cx.mods)));
        } else {
            return;
        }
        self.listening = false;
        super::stop_binding();
    }
}
impl Widget for KeyButton {
    base_impl!();
    fn size(&mut self, th: &Theme) {
        self.base.w = th.pad() + th.text_width(&self.text(), false) + th.pad();
        self.base.h = square(th);
    }
    fn on_pressed(&mut self, cx: &mut Cx, e: &Ev, used: bool) -> bool {
        if self.listening {
            let key = crate::mouse_key(e.button);
            self.bind(cx, &key);
            return true;
        }
        if self.base.mouse_over && (e.button == 0 || e.button == 1) && !used {
            self.pressed = true;
        }
        self.pressed
    }
    fn on_released(&mut self, cx: &mut Cx, _: &Ev) -> bool {
        if std::mem::take(&mut self.pressed) {
            self.listening = true;
            super::start_binding();
            cx.dirty = true;
        }
        false
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        let th = cx.th.clone();
        background(&th, r, &self.base, self.pressed);
        let (b, t) = (&self.base, self.text());
        r.text(&th, &t, b.x + b.w / 2.0 - th.text_width(&t, false) / 2.0, b.y + th.pad(), th.text.get(), false);
    }
}

/// `WindowScreen.enterAction`: takes no room; put it beside the window.
pub struct OnEnter {
    base: Base,
    pub action: Box<dyn FnMut(&mut Cx)>,
}

pub fn on_enter(action: impl FnMut(&mut Cx) + 'static) -> OnEnter {
    OnEnter { base: Base::default(), action: Box::new(action) }
}

impl Widget for OnEnter {
    base_impl!();
}
