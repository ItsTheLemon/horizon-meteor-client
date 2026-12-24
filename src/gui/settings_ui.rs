//! `DefaultSettingsWidgetFactory`, and the screens its "Select" and "Edit" buttons open.
use super::containers::{self, WindowSpec};
use super::controls::*;
use super::render::Renderer;
use super::textbox::{block_pos_edit, number_edit, text_box, Number};
use super::theme::{Col, Theme};
use super::widget::*;
use super::{Page, pickers};
use crate::nbt::{Compound, Tag};
use crate::settings::*;
use std::cell::RefCell;
use std::rc::Rc;

type Any = Rc<dyn AnySetting>;

fn value_f64(s: &Any) -> f64 {
    match s.to_tag().get("value") {
        Some(Tag::Int(v)) => *v as f64,
        Some(Tag::Long(v)) => *v as f64,
        Some(Tag::Double(v)) => *v,
        _ => 0.0,
    }
}
fn value_str(s: &Any) -> String {
    s.to_tag().str_or("value", "").to_owned()
}
fn typed<T: Value>(s: &Any) -> Setting<T> {
    s.as_any().downcast_ref::<Setting<T>>().expect("the setting's kind names its type").clone()
}

fn reset_button(s: &Any) -> Button {
    let s = s.clone();
    icon_button("reset", "Reset", move |_, _| s.reset())
}

/// `theme.settings(settings)`: a collapsible section per group, a row per setting.
pub fn settings_widget(_th: &Theme, settings: &Settings, _win: [f64; 2]) -> VList {
    filtered_settings(settings, "")
}

/// `theme.settings(settings, filter)`: only the settings with `filter` in their title.
pub fn filtered_settings(settings: &Settings, filter: &str) -> VList {
    let filter = filter.to_lowercase();
    let mut list = VList { settings: true, ..VList::default() };
    for group in settings.groups() {
        let mut all = group.settings();
        all.retain(|s| s.title().to_lowercase().contains(&filter));
        let mut table = Table::default();
        for s in &all {
            row(&mut table, s);
        }
        let g = group.clone();
        let mut section = containers::section(group.name, group.section_expanded.get(), table, move |e| g.section_expanded.set(e));
        section.base_mut().shown_if = Some(Box::new(move || all.is_empty() || all.iter().any(|s| s.is_visible())));
        list.add(section).expand_x();
    }
    list
}

fn row(t: &mut Table, s: &Any) {
    let mut title = label(s.title().to_owned()).tooltip(s.description());
    let shown = s.clone();
    title.base.shown_if = Some(Box::new(move || shown.is_visible()));
    t.add(title).top().margin_top(6.0);
    match s.kind().clone() {
        Kind::Bool => {
            let (g, st) = (s.clone(), s.clone());
            t.add(checkbox(
                move || matches!(g.to_tag().get("value"), Some(Tag::Byte(1))),
                move |_, v| {
                    st.parse(if v { "true" } else { "false" });
                },
            ))
            .expand_cell_x();
            t.add(reset_button(s));
        }
        Kind::Int { min, max, slider_min, slider_max, no_slider } => {
            let n = Number {
                min: min as f64,
                max: max as f64,
                slider_min: slider_min as f64,
                slider_max: slider_max as f64,
                places: None,
                no_slider,
                on_release: false,
            };
            let (g, st) = (s.clone(), s.clone());
            let w = number_edit(n, move || value_f64(&g), move |v| st.parse(&(v as i64).to_string()) && value_f64(&st) == v);
            t.add(w).expand_x();
            t.add(reset_button(s));
        }
        Kind::Double { min, max, slider_min, slider_max, decimal_places, on_slider_release, no_slider } => {
            let n = Number {
                min,
                max,
                slider_min,
                slider_max,
                places: Some(decimal_places as usize),
                no_slider,
                on_release: on_slider_release,
            };
            let (g, st) = (s.clone(), s.clone());
            let w = number_edit(n, move || value_f64(&g), move |v| st.parse(&v.to_string()) && value_f64(&st) == v);
            t.add(w).expand_x();
            t.add(reset_button(s));
        }
        Kind::String => {
            let (g, st) = (s.clone(), s.clone());
            let style = s.text_style();
            let mut tb = text_box(move || value_str(&g), move |_, v| {
                st.parse(v);
            });
            style.placeholder.clone_into(&mut tb.placeholder);
            if let Some(f) = style.filter {
                tb.filter = f;
            }
            if style.wide {
                tb.base.min_width = super::window_width() - super::window_width() / 4.0;
            }
            t.add(if style.starscript { tb.starscript() } else { tb }).expand_x();
            t.add(reset_button(s));
        }
        // `PotionSetting`
        Kind::Enum(names) if pickers::is_potion(names) => {
            let (item, set_again) = pickers::potion_item(value_str(s));
            let mut list = HList::default();
            list.add(item);
            let (st, again) = (s.clone(), set_again.clone());
            let set: Rc<dyn Fn(&str)> = Rc::new(move |v| {
                st.parse(v);
            });
            let mut open = pickers::opens(move |host| pickers::potion_page(host, set.clone()));
            list.add(button("Select", move |cx, b| {
                again.set(true);
                open(cx, b);
            }))
            .expand_cell_x();
            let st = s.clone();
            list.add(icon_button("reset", "Reset", move |_, _| {
                st.reset();
                set_again.set(true);
            }));
            t.add(list).expand_x();
        }
        Kind::Enum(names) => {
            let (g, st) = (s.clone(), s.clone());
            let values = names.iter().map(|n| n.to_string()).collect();
            t.add(dropdown(
                values,
                move || {
                    let v = value_str(&g);
                    names.iter().position(|n| n.eq_ignore_ascii_case(&v)).unwrap_or(0)
                },
                move |_, i| {
                    st.parse(names[i]);
                },
            ))
            .expand_cell_x();
            t.add(reset_button(s));
        }
        Kind::Color => {
            let c = typed::<SettingColor>(s);
            let mut list = HList::default();
            let get = c.clone();
            list.add(quad(move || get.get()));
            list.add(icon_button("edit", "", move |cx, _| {
                let c = c.clone();
                cx.later(move |host| super::open(host, color_page(c)));
            }));
            t.add(list).expand_x();
            t.add(reset_button(s));
        }
        Kind::ColorList => {
            let c = typed::<Vec<SettingColor>>(s);
            t.add(color_list(c, s.clone())).expand_x();
        }
        Kind::Keybind => {
            let k = typed::<Keybind>(s);
            let (g, st) = (k.clone(), k);
            let mut list = HList::default();
            list.add(key_button(
                move || g.get(),
                move |_, bind| {
                    let mut v = st.get();
                    match bind {
                        Some((key, mods)) => v.set(key, mods),
                        None => v = Keybind::none(),
                    }
                    st.set(v);
                },
            ))
            .expand_cell_x();
            list.add(reset_button(s)).expand_cell_x().right();
            t.add(list).expand_x();
        }
        Kind::BlockPos => {
            let (g, v) = (typed::<[i32; 3]>(s), typed::<[i32; 3]>(s));
            t.add(block_pos_edit(move || g.get(), move |p| {
                v.set(p);
            }))
            .expand_x();
            t.add(reset_button(s));
        }
        Kind::Vector3d { min, max, slider_min, slider_max, decimal_places, on_slider_release, no_slider } => {
            let v = typed::<[f64; 3]>(s);
            let mut inner = Table::default();
            for (i, name) in ["X: ", "Y: ", "Z: "].into_iter().enumerate() {
                let (g, st) = (v.clone(), v.clone());
                let n = Number {
                    min,
                    max,
                    slider_min,
                    slider_max,
                    places: Some(decimal_places as usize),
                    no_slider,
                    on_release: on_slider_release,
                };
                inner.add(label(name));
                inner.add(number_edit(n, move || g.get()[i], move |x| {
                    let mut p = st.get();
                    p[i] = x;
                    st.set(p)
                }))
                .expand_x();
                inner.row();
            }
            t.add(inner).expand_x();
            t.add(reset_button(s));
        }
        Kind::List(ListOf::Strings) => {
            let v = typed::<Vec<String>>(s);
            t.add(string_list(v, s.clone())).expand_x();
        }
        Kind::List(of) => {
            let v = typed::<Vec<String>>(s);
            let mut list = HList { spacing: 6.0, ..HList::default() };
            let v2 = v.clone();
            list.add(button("Select", pickers::opens(move |host| pickers::list_page(host, of, v2.clone())))).expand_cell_x();
            let mut count = label("").secondary();
            count.text = Box::new(move || v.with(|v| format!("({} selected)", v.len())));
            list.add(count);
            t.add(list).expand_cell_x();
            t.add(reset_button(s));
        }
        Kind::AmplifierMap => {
            let v = typed::<AmplifierMap>(s);
            let mut list = HList { spacing: 6.0, ..HList::default() };
            let v2 = v.clone();
            list.add(button("Select", pickers::opens(move |host| pickers::amplifier_page(host, v2.clone())))).expand_cell_x();
            let mut count = label("").secondary();
            count.text = Box::new(move || v.with(|v| format!("({} selected)", v.0.len())));
            list.add(count);
            t.add(list).expand_cell_x();
            t.add(reset_button(s));
        }
        Kind::Id(of @ (ListOf::Block | ListOf::Item)) => {
            let v = typed::<String>(s);
            let mut list = HList::default();
            let get = v.clone();
            list.add(pickers::id_item(of, move || get.get()));
            list.add(button("Select", pickers::opens(move |host| pickers::id_page(host, of, v.clone()))));
            t.add(list).expand_x();
            t.add(reset_button(s));
        }
        Kind::File(filter) => {
            let v = typed::<crate::settings::FilePath>(s);
            let mut list = HList::default();
            let set = v.clone();
            list.add(button("Select File", move |_, _| {
                let v = set.clone();
                crate::file_dialog::open(filter, move |_, path| {
                    v.set(crate::settings::FilePath(path));
                });
            }));
            let mut name = label("");
            name.text = Box::new(move || v.get().label());
            list.add(name);
            t.add(list).expand_x();
            t.add(reset_button(s));
        }
        Kind::FontFace => {
            let v = typed::<FontFace>(s);
            let mut list = HList::default();
            let mut family = label("");
            let get = v.clone();
            family.text = Box::new(move || get.get().family);
            list.add(family);
            list.add(button("Select", pickers::opens(move |_| pickers::font_page(v.clone())))).expand_cell_x();
            list.add(reset_button(s));
            t.add(list).expand_x();
        }
        // `GenericSetting` and `BlockDataSetting`: BlockESP's are the only ones
        Kind::Generic if s.name() == "default-block-config" => {
            let v = typed::<crate::settings::Generic>(s);
            t.add(icon_button("edit", "", move |cx, _| {
                let v = v.clone();
                cx.later(move |host| super::open(host, crate::modules::render::block_esp::default_page(v)));
            }));
            t.add(reset_button(s));
        }
        Kind::Keys => {
            t.add(super::custom_keys::table(typed::<crate::hud::keyboard::KeyList>(s))).expand_x();
        }
        Kind::BlockData if s.name() == "block-configs" => {
            let v = typed::<crate::settings::BlockData>(s);
            let default = crate::modules::all()
                .iter()
                .find(|m| m.info.name == "block-esp")
                .and_then(|m| m.settings.get("default-block-config"));
            if let Some(default) = default {
                let default = typed::<crate::settings::Generic>(&default);
                t.add(icon_button("edit", "", move |cx, _| {
                    let (v, d) = (v.clone(), default.clone());
                    cx.later(move |host| {
                        let page = crate::modules::render::block_esp::configs_page(host, v, d);
                        super::open(host, page);
                    });
                }))
                .expand_cell_x();
                t.add(reset_button(s));
            }
        }
        // `ProvidedStringSetting`, which nothing uses, and the data of modules without a screen
        _ => {
            t.add(reset_button(s));
        }
    }
    t.row();
}

/// `StringListSetting.fillTable`.
fn string_list(v: Setting<Vec<String>>, s: Any) -> Dynamic {
    let k = v.clone();
    dynamic(
        move || k.with(|v| v.len().to_string()),
        move || {
            let mut t = Table::default();
            let style = s.text_style();
            let n = v.with(Vec::len);
            for i in 0..n {
                let (g, st, del) = (v.clone(), v.clone(), v.clone());
                let mut tb = text_box(move || g.with(|v| v.get(i).cloned().unwrap_or_default()), |_, _| {}).on_unfocus(
                    move |_, text| {
                        let mut list = st.get();
                        if i < list.len() {
                            list[i] = text.to_owned();
                            st.set(list);
                        }
                    },
                );
                if let Some(f) = style.filter {
                    tb.filter = f;
                }
                t.add(if style.starscript { tb.starscript() } else { tb }).expand_x();
                t.add(minus(move |_, _| {
                    let mut list = del.get();
                    if i < list.len() {
                        list.remove(i);
                        del.set(list);
                    }
                }));
                t.row();
            }
            if n > 0 {
                t.add(separator("")).expand_x();
                t.row();
            }
            let add = v.clone();
            t.add(button("Add", move |_, _| {
                let mut list = add.get();
                list.push(String::new());
                add.set(list);
            }))
            .expand_x();
            t.add(reset_button(&s));
            Box::new(t)
        },
    )
}

/// `colorListW`
fn color_list(v: Setting<Vec<SettingColor>>, s: Any) -> Table {
    let mut tab = Table::default();
    let (k, list) = (v.clone(), v.clone());
    tab.add(dynamic(move || k.with(|v| v.len().to_string()), move || Box::new(color_rows(&list)))).expand_x();
    tab.row();
    tab.add(plus(move |_, _| {
        let mut list = v.get();
        list.push(SettingColor::new(255, 255, 255));
        v.set(list);
    }))
    .expand_cell_x();
    tab.add(reset_button(&s));
    tab
}

/// `colorListWFill`
fn color_rows(v: &Setting<Vec<SettingColor>>) -> Table {
    let mut t = Table::default();
    for i in 0..v.with(Vec::len) {
        let (g, edit, del) = (v.clone(), v.clone(), v.clone());
        t.add(label(format!("{i}:")));
        t.add(quad(move || g.with(|v| v.get(i).copied().unwrap_or(SettingColor::new(0, 0, 0)))));
        t.add(icon_button("edit", "", move |cx, _| {
            let list = edit.clone();
            cx.later(move |host| super::open(host, color_item_page(list, i)));
        }));
        t.add(minus(move |_, _| {
            let mut list = del.get();
            if i < list.len() {
                list.remove(i);
                del.set(list);
            }
        }))
        .expand_cell_x()
        .right();
        t.row();
    }
    t
}

// ---------------------------------------------------------------- windows

pub(crate) fn window_page(title: String, content: impl Fn(&Theme, [f64; 2], &mut containers::View) + 'static) -> Page {
    Page::Custom(window_root(title, None, content))
}

/// A `WindowScreen` with its `enterAction`.
#[allow(clippy::type_complexity)]
pub(crate) fn window_root(
    title: String,
    enter: Option<Rc<dyn Fn(&mut Cx)>>,
    content: impl Fn(&Theme, [f64; 2], &mut containers::View) + 'static,
) -> Rc<dyn Fn(&Theme, [f64; 2]) -> Box<dyn Widget>> {
    Rc::new(move |th, win| {
        let mut view = containers::view(win[1] - th.s(128.0));
        view.only_when_over = false;
        content(th, win, &mut view);
        let spec = WindowSpec { title: &title, id: None, icon: None, lead: None, padding: 8.0, spacing: 3.0, win };
        let mut root = Stack::default();
        root.add(containers::window(th, spec, view)).center_x();
        if let Some(e) = enter.clone() {
            root.add(super::controls::on_enter(move |cx| e(cx)));
        }
        Box::new(root)
    })
}

// ---------------------------------------------------------------- colour

type Get = Rc<dyn Fn() -> SettingColor>;
type Put = Rc<dyn Fn(SettingColor)>;

pub fn color_page(c: Setting<SettingColor>) -> Page {
    let (g, p, r) = (c.clone(), c.clone(), c);
    color_screen(Rc::new(move || g.get()), Rc::new(move |v| { p.set(v); }), Rc::new(move || r.reset()))
}

fn color_item_page(list: Setting<Vec<SettingColor>>, i: usize) -> Page {
    let (g, p, r) = (list.clone(), list.clone(), list);
    color_screen(
        Rc::new(move || g.with(|v| v.get(i).copied().unwrap_or(SettingColor::new(0, 0, 0)))),
        Rc::new(move |c| {
            let mut v = p.get();
            if i < v.len() {
                v[i] = c;
                p.set(v);
            }
        }),
        Rc::new(move || r.changed()),
    )
}

/// Hue, saturation and value of the colour as last seen: they survive greys and black.
#[derive(Default)]
struct Hsv {
    hue: f64,
    sat: f64,
    val: f64,
    /// `WHueQuad.handleX`, in widths.
    hue_handle: f64,
    seen: Option<[i32; 3]>,
}

impl Hsv {
    fn follow(&mut self, c: SettingColor) {
        if self.seen == Some([c.r, c.g, c.b]) {
            return;
        }
        self.seen = Some([c.r, c.g, c.b]);
        let (min, max) = (c.r.min(c.g).min(c.b) as f64, c.r.max(c.g).max(c.b) as f64);
        let delta = max - min;
        self.val = max / 255.0;
        self.sat = if delta == 0.0 { 0.0 } else { delta / max };
        self.hue = if delta < 0.00001 || max <= 0.0 {
            0.0
        } else {
            let h = if c.r as f64 >= max {
                (c.g - c.b) as f64 / delta
            } else if c.g as f64 >= max {
                2.0 + (c.b - c.r) as f64 / delta
            } else {
                4.0 + (c.r - c.g) as f64 / delta
            } * 60.0;
            if h < 0.0 { h + 360.0 } else { h }
        };
        self.hue_handle = self.hue / 360.0;
    }
    fn rgb(hue: f64, s: f64, v: f64) -> [i32; 3] {
        let h = if hue >= 360.0 { 0.0 } else { hue } / 60.0;
        let (i, f) = (h as i32, h - h.floor());
        let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
        let (r, g, b) = match i {
            0 => (v, t, p),
            1 => (q, v, p),
            2 => (p, v, t),
            3 => (p, q, v),
            4 => (t, p, v),
            _ => (v, p, q),
        };
        [(r * 255.0) as i32, (g * 255.0) as i32, (b * 255.0) as i32]
    }
    fn write(&mut self, get: &Get, put: &Put) {
        let [r, g, b] = Self::rgb(self.hue, self.sat, self.val);
        let mut c = get();
        (c.r, c.g, c.b) = (r, g, b);
        c.validate();
        self.seen = Some([c.r, c.g, c.b]);
        put(c);
    }
}

/// `WBrightnessQuad` (`hue: false`) and `WHueQuad`.
struct Picker {
    base: Base,
    hue: bool,
    hsv: Rc<RefCell<Hsv>>,
    get: Get,
    put: Put,
    dragging: bool,
}

impl Picker {
    fn drag(&mut self, mx: f64, my: f64) {
        let b = &self.base;
        let mut h = self.hsv.borrow_mut();
        let x = ((mx - b.x) / b.w).clamp(0.0, 1.0);
        if self.hue {
            h.hue_handle = x;
            h.hue = x * b.w / (b.w - 4.0) * 360.0;
        } else {
            h.sat = x;
            h.val = 1.0 - ((my - b.y) / b.h).clamp(0.0, 1.0);
        }
        h.write(&self.get, &self.put);
    }
}

impl Widget for Picker {
    base_impl!();
    fn size(&mut self, th: &Theme) {
        self.base.w = th.s(75.0);
        // the brightness square is as high as the layout last made it wide
        self.base.h = if self.hue { th.s(10.0) } else { self.base.h.max(th.s(75.0)) };
    }
    fn on_pressed(&mut self, _: &mut Cx, e: &Ev, used: bool) -> bool {
        if self.base.mouse_over && !used && !super::doubled() {
            self.dragging = true;
            self.drag(e.x, e.y);
            return true;
        }
        false
    }
    fn mouse_moved(&mut self, _: &mut Cx, mouse: [f64; 2], _: [f64; 2]) {
        self.base.mouse_over = self.base.is_over(mouse[0], mouse[1]);
        if self.dragging {
            self.drag(mouse[0], mouse[1]);
        }
    }
    fn holds(&mut self) -> bool {
        self.dragging
    }
    fn on_released(&mut self, _: &mut Cx, _: &Ev) -> bool {
        self.dragging = false;
        false
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        let th = cx.th.clone();
        self.hsv.borrow_mut().follow((self.get)());
        let white = Col::new(255, 255, 255);
        let s = th.s(2.0);
        if !self.hue && self.base.h.round() != self.base.w.round() {
            self.base.h = self.base.w.round();
            cx.dirty = true;
        }
        let (x, y, w, h) = (self.base.x, self.base.y, self.base.w, self.base.h);
        let v = self.hsv.borrow();
        if self.hue {
            let hues: [[i32; 3]; 7] = [[255, 0, 0], [255, 255, 0], [0, 255, 0], [0, 255, 255], [0, 0, 255], [255, 0, 255], [255, 0, 0]];
            let sw = w / 6.0;
            for i in 0..6 {
                let [a, b] = [hues[i], hues[i + 1]].map(|c| Col::new(c[0], c[1], c[2]));
                r.quad4(x + sw * i as f64, y, sw, h, [a, b, b, a]);
            }
            r.quad(x + v.hue_handle * w - s / 2.0, y, s, h, white);
        } else {
            let [cr, cg, cb] = Hsv::rgb(v.hue, 1.0, 1.0);
            let black = Col::new(0, 0, 0);
            r.quad4(x, y, w, h, [white, Col::new(cr, cg, cb), black, black]);
            r.quad(x + v.sat * w - s / 2.0, y + (1.0 - v.val) * h - s / 2.0, s, s, white);
        }
    }
}

/// `ColorSettingScreen`.
fn color_screen(get: Get, put: Put, reset: Rc<dyn Fn()>) -> Page {
    let hsv: Rc<RefCell<Hsv>> = Rc::default();
    let (g, p) = (get.clone(), put.clone());
    let clipboard = move |host: &dyn mod_api::ClientHost, paste: bool| {
        if !paste {
            copy_nbt(host, &g().to_tag());
        } else if let Some(c) = pasted_color(host) {
            p(c);
        }
    };
    let clipboard = Rc::new(clipboard);
    let keys = clipboard.clone();
    Page::Copied(keys, window_root("Select Color".to_owned(), None, move |_, _, view| {
        let g = get.clone();
        view.add(quad(move || g())).expand_x();
        for hue in [false, true] {
            let p = Picker { base: Base::default(), hue, hsv: hsv.clone(), get: get.clone(), put: put.clone(), dragging: false };
            view.add(p).expand_x();
        }
        let mut t = Table::default();
        for (i, name) in ["R:", "G:", "B:", "A:"].into_iter().enumerate() {
            let (g, g2, p) = (get.clone(), get.clone(), put.clone());
            let n = Number { min: 0.0, max: 255.0, slider_min: 0.0, slider_max: 255.0, places: None, no_slider: false, on_release: false };
            t.add(label(name));
            t.add(number_edit(n, move || { let c = g(); [c.r, c.g, c.b, c.a][i] as f64 }, move |x| {
                let mut c = g2();
                *[&mut c.r, &mut c.g, &mut c.b, &mut c.a][i] = x as i32;
                c.validate();
                p(c);
                true
            }))
            .expand_x();
            t.row();
        }
        view.add(t).expand_x();

        let mut rainbow = HList::default();
        rainbow.add(label("Rainbow: "));
        let (g, g2, p) = (get.clone(), get.clone(), put.clone());
        rainbow
            .add(checkbox(move || g().rainbow, move |_, v| {
                let mut c = g2();
                c.rainbow = v;
                p(c);
            }))
            .expand_cell_x()
            .right();
        view.add(rainbow).expand_x();

        let mut bottom = HList::default();
        bottom.add(button("Back", |cx, _| cx.later(super::back))).expand_x();
        let (copy, paste) = (clipboard.clone(), clipboard.clone());
        bottom.add(icon_button("copy", "Copy config", move |cx, _| copy(cx.host, false)));
        bottom.add(icon_button("paste", "Paste config", move |cx, _| paste(cx.host, true)));
        let r = reset.clone();
        bottom.add(icon_button("reset", "Reset", move |_, _| r()));
        view.add(bottom).expand_x();
    }))
}

// ---------------------------------------------------------------- clipboard (`NbtUtils`)

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64(data: &[u8]) -> String {
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |a, (i, &b)| a | (b as u32) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() { BASE64[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

pub fn unbase64(text: &str) -> Option<Vec<u8>> {
    let (mut bits, mut n) = (0u32, 0u32);
    let mut data = Vec::new();
    for c in text.trim().bytes().take_while(|&c| c != b'=') {
        let v = BASE64.iter().position(|&b| b == c)? as u32;
        bits = bits << 6 | v;
        n += 6;
        if n >= 8 {
            n -= 8;
            data.push((bits >> n) as u8);
        }
    }
    Some(data)
}

/// `NbtIo.writeCompressed`
pub fn zipped(tag: &Compound) -> Option<Vec<u8>> {
    use std::io::Write;
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&crate::nbt::write(tag)).and_then(|()| gz.finish()).ok()
}

/// `NbtIo.readCompressed`
pub fn unzipped(data: &[u8]) -> Option<Compound> {
    use std::io::Read;
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(data).take(64 << 20).read_to_end(&mut raw).ok()?;
    crate::nbt::read(&raw)
}

/// Base64 of the gzipped tag, as Meteor copies it.
pub fn copy_nbt(host: &dyn mod_api::ClientHost, tag: &Compound) {
    if let Some(data) = zipped(tag) {
        host.set_clipboard_text(&base64(&data));
    }
}

pub fn paste_nbt(host: &dyn mod_api::ClientHost) -> Option<Compound> {
    unzipped(&unbase64(&host.clipboard_text()?)?)
}

/// A Meteor colour, `r,g,b[,a]` or `#rrggbb[aa]`.
fn pasted_color(host: &dyn mod_api::ClientHost) -> Option<SettingColor> {
    if let Some(t) = paste_nbt(host) {
        if ["r", "g", "b", "a", "rainbow"].iter().all(|k| t.contains(k)) {
            return Some(SettingColor::from_tag(&t));
        }
    }
    let text = host.clipboard_text()?;
    parsed_color(text.trim())
}

/// `parseRGBA`, then `parseHex`.
fn parsed_color(text: &str) -> Option<SettingColor> {
    let digits: String = text.chars().filter(|c| c.is_ascii_digit() || matches!(c, '|' | ',')).collect();
    let parts: Option<Vec<i32>> = digits.trim_end_matches(',').split(',').map(|p| p.parse().ok()).collect();
    match parts.as_deref() {
        Some(&[r, g, b]) => return Some(SettingColor::new(r, g, b)),
        Some(&[r, g, b, a]) => return Some(SettingColor::rgba(r, g, b, a)),
        _ => {}
    }
    let hex: String = text.strip_prefix('#')?.to_lowercase().chars().filter(char::is_ascii_hexdigit).collect();
    let part = |i: usize| i32::from_str_radix(&hex[i..i + 2], 16).ok();
    let a = match hex.len() {
        6 => 255,
        8 => part(6)?,
        _ => return None,
    };
    Some(SettingColor::rgba(part(0)?, part(2)?, part(4)?, a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_pasted_colors() {
        let read = |t: &str| parsed_color(t).map(|c| [c.r, c.g, c.b, c.a]);
        assert_eq!(read("rgb(1, 2, 3)"), Some([1, 2, 3, 255]));
        assert_eq!(read("1,2,3,4"), Some([1, 2, 3, 4]));
        assert_eq!(read("#0A0b0C"), Some([10, 11, 12, 255]));
        assert_eq!(read("#0a0b0c0d"), Some([10, 11, 12, 13]));
        assert_eq!(read("0a0b0c"), None);
        assert_eq!(read("#0a0b"), None);
        assert_eq!(read("1,2"), None);
    }
}
