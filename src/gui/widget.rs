//! `gui.widgets`: the widget base, cells and the list/table containers. Positions are window pixels.
use super::render::Renderer;
use super::theme::Theme;
use mod_api::ClientHost;
use std::rc::Rc;

/// Something a widget asks for that needs a writable host; run after the event.
pub type Action = Box<dyn FnOnce(&mut dyn ClientHost)>;

pub struct Cx<'a> {
    pub th: Rc<Theme>,
    pub host: &'a dyn ClientHost,
    pub win: [f64; 2],
    pub queue: &'a mut Vec<Action>,
    /// GLFW modifier bits of the input being handled.
    pub mods: u32,
    /// `invalidate()`: lay the screen out again after this event or frame.
    pub dirty: bool,
    /// Whether the mouse is over the view being drawn: only then its widgets show their tooltips.
    pub view_over: bool,
}

impl Cx<'_> {
    pub fn later(&mut self, f: impl FnOnce(&mut dyn ClientHost) + 'static) {
        self.queue.push(Box::new(f));
    }
}

#[derive(Default)]
pub struct Base {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Unscaled.
    pub min_width: f64,
    pub mouse_over: bool,
    pub over_time: f64,
    pub tooltip: Option<String>,
    /// `instantTooltips`
    pub instant: bool,
    /// Invisible settings take no room.
    pub shown_if: Option<Box<dyn Fn() -> bool>>,
    pub hidden: bool,
}

impl Base {
    pub fn is_over(&self, mx: f64, my: f64) -> bool {
        mx >= self.x && mx <= self.x + self.w && my >= self.y && my <= self.y + self.h
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AlignX {
    Left,
    Center,
    Right,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AlignY {
    Top,
    Center,
    Bottom,
}

pub struct Cell {
    pub widget: Box<dyn Widget>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Unscaled: top, right, bottom, left.
    pub pad: [f64; 4],
    pub margin_top: f64,
    pub align_x: AlignX,
    pub align_y: AlignY,
    pub expand_widget_x: bool,
    pub expand_widget_y: bool,
    pub expand_cell_x: bool,
    /// `group(name)`: its column in a table is as wide as the group's widest.
    pub group: Option<&'static str>,
}

impl Cell {
    pub fn new(widget: Box<dyn Widget>) -> Self {
        Cell {
            widget,
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            pad: [0.0; 4],
            margin_top: 0.0,
            align_x: AlignX::Left,
            align_y: AlignY::Center,
            expand_widget_x: false,
            expand_widget_y: false,
            expand_cell_x: false,
            group: None,
        }
    }
    pub fn expand_x(&mut self) -> &mut Self {
        self.expand_widget_x = true;
        self.expand_cell_x = true;
        self
    }
    pub fn expand_widget_x(&mut self) -> &mut Self {
        self.expand_widget_x = true;
        self
    }
    pub fn expand_cell_x(&mut self) -> &mut Self {
        self.expand_cell_x = true;
        self
    }
    pub fn center_x(&mut self) -> &mut Self {
        self.align_x = AlignX::Center;
        self
    }
    pub fn right(&mut self) -> &mut Self {
        self.align_x = AlignX::Right;
        self
    }
    pub fn top(&mut self) -> &mut Self {
        self.align_y = AlignY::Top;
        self
    }
    pub fn center_y(&mut self) -> &mut Self {
        self.align_y = AlignY::Center;
        self
    }
    pub fn bottom(&mut self) -> &mut Self {
        self.align_y = AlignY::Bottom;
        self
    }
    pub fn pad(&mut self, v: f64) -> &mut Self {
        self.pad = [v; 4];
        self
    }
    pub fn pad_h(&mut self, v: f64) -> &mut Self {
        self.pad[1] = v;
        self.pad[3] = v;
        self
    }
    pub fn pad_top(&mut self, v: f64) -> &mut Self {
        self.pad[0] = v;
        self
    }
    pub fn pad_right(&mut self, v: f64) -> &mut Self {
        self.pad[1] = v;
        self
    }
    pub fn pad_bottom(&mut self, v: f64) -> &mut Self {
        self.pad[2] = v;
        self
    }
    pub fn margin_top(&mut self, v: f64) -> &mut Self {
        self.margin_top = v;
        self
    }
    /// Scaled pads: top, right, bottom, left.
    fn p(&self, th: &Theme) -> [f64; 4] {
        self.pad.map(|v| th.s(v))
    }
    fn outer_w(&self, th: &Theme) -> f64 {
        let p = self.p(th);
        p[3] + self.widget.base().w + p[1]
    }
    fn outer_h(&self, th: &Theme) -> f64 {
        let p = self.p(th);
        p[0] + self.widget.base().h + p[2]
    }
    /// `Cell.alignWidget`.
    pub fn align(&mut self, th: &Theme) {
        let mt = th.s(self.margin_top);
        let (x, y, w, h) = (self.x, self.y, self.w, self.h);
        let b = self.widget.base_mut();
        if self.expand_widget_x {
            b.x = x;
            b.w = w;
        } else {
            b.x = match self.align_x {
                AlignX::Left => x,
                AlignX::Center => x + w / 2.0 - b.w / 2.0,
                AlignX::Right => x + w - b.w,
            }
            .round();
        }
        if self.expand_widget_y {
            b.y = y;
            b.h = h;
        } else {
            b.y = match self.align_y {
                AlignY::Top => y + mt,
                AlignY::Center => y + h / 2.0 - b.h / 2.0,
                AlignY::Bottom => y + h - b.h,
            }
            .round();
        }
    }
}

pub struct Ev {
    pub x: f64,
    pub y: f64,
    pub button: i32,
}

#[allow(unused_variables)]
thread_local! {
    /// Sizes are asked for with the invisible settings.
    static WITH_HIDDEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub trait Widget: std::any::Any {
    /// For the debug view's log.
    fn class(&self) -> &'static str {
        std::any::type_name::<Self>()
    }
    fn base(&self) -> &Base;
    fn base_mut(&mut self) -> &mut Base;
    fn children(&mut self) -> &mut [Cell] {
        &mut []
    }
    /// `onCalculateSize`; children are already sized.
    fn size(&mut self, th: &Theme) {
        let (mut w, mut h) = (0.0f64, 0.0f64);
        for c in self.children() {
            w = w.max(c.outer_w(th));
            h = h.max(c.outer_h(th));
        }
        let b = self.base_mut();
        (b.w, b.h) = (w, h);
    }
    /// `onCalculateWidgetPositions`.
    fn place(&mut self, th: &Theme) {
        let (x, y, w, h) = (self.base().x, self.base().y, self.base().w, self.base().h);
        for c in self.children() {
            let p = c.p(th);
            (c.x, c.y, c.w, c.h) = (x + p[3], y + p[0], w - p[3] - p[1], h - p[0] - p[2]);
            c.align(th);
        }
    }
    fn calculate_size(&mut self, th: &Theme) {
        let b = self.base_mut();
        b.hidden = !WITH_HIDDEN.get() && b.shown_if.as_ref().is_some_and(|f| !f());
        for c in self.children() {
            c.widget.calculate_size(th);
        }
        self.size(th);
        let b = self.base_mut();
        b.w = b.w.max(th.s(b.min_width)).round();
        b.h = b.h.round();
    }
    fn calculate_positions(&mut self, th: &Theme) {
        let b = self.base_mut();
        b.x = b.x.round();
        b.y = b.y.round();
        self.place(th);
        for c in self.children() {
            c.widget.calculate_positions(th);
        }
    }
    fn translate(&mut self, dx: f64, dy: f64) {
        let b = self.base_mut();
        b.x = (b.x + dx).round();
        b.y = (b.y + dy).round();
        for c in self.children() {
            c.x += dx;
            c.y += dy;
            c.widget.translate(dx, dy);
        }
    }

    /// Whether events and drawing reach this child (views only pass them to what is in sight).
    fn passes(&self, child: &Base) -> bool {
        true
    }
    fn shows(&self, child: &Base) -> bool {
        true
    }
    /// Whether child `i` takes presses and scrolling.
    fn takes(&mut self, i: usize) -> bool {
        let b = self.children()[i].widget.base();
        let (hidden, probe) = (b.hidden, Base { x: b.x, y: b.y, w: b.w, h: b.h, ..Base::default() });
        !hidden && self.passes(&probe)
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, mouse: [f64; 2], delta: f64) {}
    fn render(&mut self, cx: &mut Cx, r: &mut Renderer, mouse: [f64; 2], delta: f64) {
        self.tick_tooltip(cx, r, mouse, delta);
        self.draw(cx, r, mouse, delta);
        self.render_children(cx, r, mouse, delta);
    }
    fn tick_tooltip(&mut self, cx: &mut Cx, r: &mut Renderer, mouse: [f64; 2], delta: f64) {
        let b = self.base_mut();
        if b.tooltip.is_some() && b.is_over(mouse[0], mouse[1]) {
            b.over_time += delta;
            if (b.instant || b.over_time >= 1.0) && cx.view_over {
                r.tooltip = b.tooltip.clone();
            }
        } else {
            b.over_time = 0.0;
        }
    }
    fn render_children(&mut self, cx: &mut Cx, r: &mut Renderer, mouse: [f64; 2], delta: f64) {
        let bottom = cx.win[1];
        for i in 0..self.children().len() {
            let b = self.children()[i].widget.base();
            let (hidden, probe) = (b.hidden, Base { x: b.x, y: b.y, w: b.w, h: b.h, ..Base::default() });
            let shown = !hidden && probe.y <= bottom && probe.y + probe.h > 0.0 && self.shows(&probe);
            if shown {
                self.children()[i].widget.render(cx, r, mouse, delta);
            }
        }
    }

    fn mouse_moved(&mut self, cx: &mut Cx, mouse: [f64; 2], last: [f64; 2]) {
        for c in self.children() {
            c.widget.mouse_moved(cx, mouse, last);
        }
        let b = self.base_mut();
        b.mouse_over = b.is_over(mouse[0], mouse[1]);
    }
    fn mouse_pressed(&mut self, cx: &mut Cx, e: &Ev, used: bool) -> bool {
        self.children_pressed(cx, e, used) || self.on_pressed(cx, e, used)
    }
    fn children_pressed(&mut self, cx: &mut Cx, e: &Ev, mut used: bool) -> bool {
        for i in 0..self.children().len() {
            if self.takes(i) && self.children()[i].widget.mouse_pressed(cx, e, used) {
                used = true;
            }
        }
        used
    }
    fn on_pressed(&mut self, cx: &mut Cx, e: &Ev, used: bool) -> bool {
        false
    }
    fn mouse_released(&mut self, cx: &mut Cx, e: &Ev) -> bool {
        self.children_released(cx, e) || self.on_released(cx, e)
    }
    fn children_released(&mut self, cx: &mut Cx, e: &Ev) -> bool {
        for c in self.children() {
            if c.widget.mouse_released(cx, e) {
                return true;
            }
        }
        false
    }
    fn on_released(&mut self, cx: &mut Cx, e: &Ev) -> bool {
        false
    }
    fn scrolled(&mut self, cx: &mut Cx, amount: f64) -> bool {
        for i in 0..self.children().len() {
            if self.takes(i) && self.children()[i].widget.scrolled(cx, amount) {
                return true;
            }
        }
        false
    }
    fn key_pressed(&mut self, cx: &mut Cx, key: &str, repeat: bool) -> bool {
        for c in self.children() {
            if c.widget.key_pressed(cx, key, repeat) {
                return true;
            }
        }
        false
    }
    fn char_typed(&mut self, cx: &mut Cx, ch: char) -> bool {
        for c in self.children() {
            if c.widget.char_typed(cx, ch) {
                return true;
            }
        }
        false
    }
    /// `isFocused()`: a view passes everything on to it, wherever the mouse is.
    fn holds(&mut self) -> bool {
        self.children().iter_mut().any(|c| c.widget.holds())
    }
    /// Text boxes: whether this is one, and its focus.
    fn focus(&mut self) -> Option<&mut bool> {
        None
    }
}

/// A part that is rebuilt when `key` changes (lists that grow, search results).
pub struct Dynamic {
    base: Base,
    cells: Vec<Cell>,
    key: Box<dyn Fn() -> String>,
    build: Box<dyn FnMut() -> Box<dyn Widget>>,
    built: Option<String>,
}
pub fn dynamic(key: impl Fn() -> String + 'static, build: impl FnMut() -> Box<dyn Widget> + 'static) -> Dynamic {
    Dynamic { base: Base::default(), cells: Vec::new(), key: Box::new(key), build: Box::new(build), built: None }
}
impl Widget for Dynamic {
    base_impl!();
    fn children(&mut self) -> &mut [Cell] {
        &mut self.cells
    }
    fn calculate_size(&mut self, th: &Theme) {
        let key = (self.key)();
        if self.built.as_ref() != Some(&key) {
            let mut c = Cell::new((self.build)());
            c.expand_x();
            self.cells = vec![c];
            self.built = Some(key);
        }
        self.cells[0].widget.calculate_size(th);
        self.size(th);
        self.base.w = self.base.w.max(th.s(self.base.min_width)).round();
        self.base.h = self.base.h.round();
    }
}

/// Every widget below `root`, `root` included.
pub fn visit(root: &mut dyn Widget, f: &mut dyn FnMut(&mut dyn Widget)) {
    f(root);
    for c in root.children() {
        visit(c.widget.as_mut(), f);
    }
}

macro_rules! base_impl {
    () => {
        fn base(&self) -> &crate::gui::widget::Base {
            &self.base
        }
        fn base_mut(&mut self) -> &mut crate::gui::widget::Base {
            &mut self.base
        }
    };
}
pub(crate) use base_impl;

pub trait Container {
    fn cells(&mut self) -> &mut Vec<Cell>;
    fn add<W: Widget>(&mut self, w: W) -> &mut Cell {
        let cells = self.cells();
        cells.push(Cell::new(Box::new(w)));
        cells.last_mut().expect("just pushed")
    }
}

/// A plain `WContainer`: children stacked on top of each other.
#[derive(Default)]
pub struct Stack {
    pub base: Base,
    pub cells: Vec<Cell>,
}
impl Widget for Stack {
    base_impl!();
    fn children(&mut self) -> &mut [Cell] {
        &mut self.cells
    }
}
impl Container for Stack {
    fn cells(&mut self) -> &mut Vec<Cell> {
        &mut self.cells
    }
}

pub struct VList {
    pub base: Base,
    pub cells: Vec<Cell>,
    pub spacing: f64,
    /// Width taken by a view's scrollbar.
    pub width_remove: f64,
    /// As wide as with its invisible settings (`DefaultSettingsWidgetFactory.create`).
    pub settings: bool,
}
impl Default for VList {
    fn default() -> Self {
        VList { base: Base::default(), cells: Vec::new(), spacing: 3.0, width_remove: 0.0, settings: false }
    }
}
impl VList {
    pub fn size_list(&mut self, th: &Theme) {
        let (mut w, mut h) = (0.0f64, 0.0);
        for (i, c) in self.cells.iter().enumerate() {
            w = w.max(c.outer_w(th));
            h += c.outer_h(th) + if i > 0 { th.s(self.spacing) } else { 0.0 };
        }
        (self.base.w, self.base.h) = (w, h);
    }
    pub fn place_list(&mut self, th: &Theme) {
        let mut y = self.base.y;
        for (i, c) in self.cells.iter_mut().enumerate() {
            if i > 0 {
                y += th.s(self.spacing);
            }
            let p = c.p(th);
            y += p[0];
            c.x = self.base.x + p[3];
            c.y = y;
            c.w = self.base.w - self.width_remove - p[3] - p[1];
            c.h = c.widget.base().h;
            c.align(th);
            y += c.h + p[2];
        }
    }
}
impl Widget for VList {
    base_impl!();
    fn children(&mut self) -> &mut [Cell] {
        &mut self.cells
    }
    fn size(&mut self, th: &Theme) {
        let full = (self.settings && !WITH_HIDDEN.get()).then(|| {
            WITH_HIDDEN.set(true);
            for c in &mut self.cells {
                c.widget.calculate_size(th);
            }
            self.size_list(th);
            WITH_HIDDEN.set(false);
            for c in &mut self.cells {
                c.widget.calculate_size(th);
            }
            self.base.w.round()
        });
        self.size_list(th);
        // the width in pixels is taken as a minimum, which is scaled again
        self.base.w = self.base.w.max(full.map_or(0.0, |w| th.s(w)));
    }
    fn place(&mut self, th: &Theme) {
        self.place_list(th);
    }
}
impl Container for VList {
    fn cells(&mut self) -> &mut Vec<Cell> {
        &mut self.cells
    }
}

pub struct HList {
    pub base: Base,
    pub cells: Vec<Cell>,
    pub spacing: f64,
    pub(crate) calculated: f64,
}
impl Default for HList {
    fn default() -> Self {
        HList { base: Base::default(), cells: Vec::new(), spacing: 3.0, calculated: 0.0 }
    }
}
impl Widget for HList {
    base_impl!();
    fn children(&mut self) -> &mut [Cell] {
        &mut self.cells
    }
    fn size(&mut self, th: &Theme) {
        let (mut w, mut h) = (0.0, 0.0f64);
        for (i, c) in self.cells.iter().enumerate() {
            w += c.outer_w(th) + if i > 0 { th.s(self.spacing) } else { 0.0 };
            h = h.max(c.outer_h(th));
        }
        (self.base.w, self.base.h) = (w, h);
        self.calculated = w;
    }
    fn place(&mut self, th: &Theme) {
        let fill = self.cells.iter().filter(|c| c.expand_cell_x).count();
        let extra = if fill > 0 { (self.base.w - self.calculated) / fill as f64 } else { 0.0 };
        let mut x = self.base.x;
        for (i, c) in self.cells.iter_mut().enumerate() {
            if i > 0 {
                x += th.s(self.spacing);
            }
            let p = c.p(th);
            x += p[3];
            c.x = x;
            c.y = self.base.y + p[0];
            c.w = c.widget.base().w + if c.expand_cell_x { extra } else { 0.0 };
            // twice the top one, as in Java
            c.h = self.base.h - p[0] - p[0];
            c.align(th);
            x += c.w + p[1];
        }
    }
}
impl Container for HList {
    fn cells(&mut self) -> &mut Vec<Cell> {
        &mut self.cells
    }
}

pub struct Table {
    pub base: Base,
    pub cells: Vec<Cell>,
    /// Index of the first cell after each finished row.
    ends: Vec<usize>,
    widths: Vec<f64>,
    heights: Vec<f64>,
    pub horizontal_spacing: f64,
}
impl Default for Table {
    fn default() -> Self {
        Table {
            base: Base::default(),
            cells: Vec::new(),
            ends: Vec::new(),
            widths: Vec::new(),
            heights: Vec::new(),
            horizontal_spacing: 3.0,
        }
    }
}
impl Table {
    pub fn row(&mut self) {
        self.ends.push(self.cells.len());
    }
    fn rows(&self) -> Vec<std::ops::Range<usize>> {
        let mut out = Vec::new();
        let mut start = 0;
        for &e in self.ends.iter().chain(std::iter::once(&self.cells.len())) {
            if e > start {
                if !self.cells[start].widget.base().hidden {
                    out.push(start..e);
                }
                start = e;
            }
        }
        out
    }
}
impl Widget for Table {
    base_impl!();
    fn children(&mut self) -> &mut [Cell] {
        &mut self.cells
    }
    fn size(&mut self, th: &Theme) {
        self.widths.clear();
        self.heights.clear();
        for row in self.rows() {
            let mut h = 0.0f64;
            for (col, c) in self.cells[row].iter().enumerate() {
                if col >= self.widths.len() {
                    self.widths.push(0.0);
                }
                self.widths[col] = self.widths[col].max(c.outer_w(th));
                h = h.max(c.outer_h(th));
            }
            self.heights.push(h);
        }
        let mut groups: Vec<(&'static str, Vec<usize>)> = Vec::new();
        for row in self.rows() {
            for (col, c) in self.cells[row].iter().enumerate() {
                let Some(name) = c.group else { continue };
                match groups.iter_mut().find(|g| g.0 == name) {
                    Some(g) => g.1.push(col),
                    None => groups.push((name, vec![col])),
                }
            }
        }
        for (_, cols) in groups {
            let widest = cols.iter().map(|&c| self.widths[c]).fold(0.0, f64::max);
            cols.iter().for_each(|&c| self.widths[c] = widest);
        }
        let (sp, sx) = (th.s(3.0), th.s(self.horizontal_spacing));
        let total = |v: &[f64], sp: f64| v.iter().sum::<f64>() + sp * v.len().saturating_sub(1) as f64;
        (self.base.w, self.base.h) = (total(&self.widths, sx), total(&self.heights, sp));
    }
    fn place(&mut self, th: &Theme) {
        let (sp, sx) = (th.s(3.0), th.s(self.horizontal_spacing));
        let mut y = self.base.y;
        let rows = self.rows();
        let mut start = 0;
        for c in &mut self.cells {
            // cells of dropped rows must not catch the mouse where they used to be
            if !rows.iter().any(|r| r.contains(&start)) {
                let b = c.widget.base_mut();
                (b.hidden, b.w, b.h) = (true, 0.0, 0.0);
            } else {
                c.widget.base_mut().hidden = false;
            }
            start += 1;
        }
        for (ri, row) in rows.into_iter().enumerate() {
            let row_h = self.heights.get(ri).copied().unwrap_or(0.0);
            let n = row.len();
            let fill = self.cells[row.clone()].iter().filter(|c| c.expand_cell_x).count();
            let row_w = self.widths[..n].iter().sum::<f64>() + sx * n.saturating_sub(1) as f64;
            let extra = if fill > 0 { (self.base.w - row_w) / fill as f64 } else { 0.0 };
            let mut x = self.base.x;
            for (col, c) in self.cells[row].iter_mut().enumerate() {
                let cw = self.widths[col] + if c.expand_cell_x { extra } else { 0.0 };
                // a table's pads only make its columns wider
                (c.x, c.y, c.w, c.h) = (x, y, cw, row_h);
                c.align(th);
                x += cw + sx;
            }
            y += row_h + sp;
        }
    }
}
impl Container for Table {
    fn cells(&mut self) -> &mut Vec<Cell> {
        &mut self.cells
    }
}
