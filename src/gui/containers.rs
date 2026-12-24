//! `WView`, `WSection` and `WWindow` as the Meteor theme draws them.
use super::controls;
use super::render::Renderer;
use super::theme::Theme;
use super::widget::*;

// ---------------------------------------------------------------- view

pub struct View {
    pub list: VList,
    /// Window pixels.
    pub max_height: f64,
    pub only_when_over: bool,
    pub scrollbar: bool,
    can_scroll: bool,
    actual: f64,
    scroll: f64,
    target: f64,
    focused: bool,
    handle_over: bool,
}

pub fn view(max_height: f64) -> View {
    View {
        list: VList::default(),
        max_height,
        only_when_over: true,
        scrollbar: true,
        can_scroll: false,
        actual: 0.0,
        scroll: 0.0,
        target: 0.0,
        focused: false,
        handle_over: false,
    }
}

impl View {
    pub fn scroll_position(&self) -> f64 {
        self.scroll
    }
    pub fn set_scroll(&mut self, v: f64) {
        (self.scroll, self.target) = (v, v);
    }
    fn handle(&self, th: &Theme) -> [f64; 4] {
        let b = &self.list.base;
        let (w, h) = (th.s(6.0), b.h / self.actual * b.h);
        let y = b.y + (b.h - h) * (self.scroll / (self.actual - b.h));
        [b.x + b.w - w, y, w, h]
    }
    fn in_view(&self, c: &Base) -> bool {
        let b = &self.list.base;
        c.y < b.y + b.h && c.y + c.h > b.y
    }
    fn shift(&mut self, dy: f64) {
        for c in &mut self.list.cells {
            c.y += dy;
            c.widget.translate(0.0, dy);
        }
    }
}

impl View {
    fn draw_view(&mut self, cx: &mut Cx, r: &mut Renderer, mouse: [f64; 2], delta: f64) {
        let th = cx.th.clone();
        if self.can_scroll {
            let max = self.actual - self.list.base.h;
            let before = self.scroll;
            let diff = self.target - self.scroll;
            if diff.abs() < 1.0 {
                self.scroll = self.target;
            } else {
                let by = th.s(delta * 300.0 + delta * 100.0 * (diff.abs() / 10.0)).round();
                self.scroll = if diff > 0.0 { (self.scroll + by).min(self.target) } else { (self.scroll - by).max(self.target) };
            }
            self.scroll = self.scroll.clamp(0.0, max.max(0.0));
            if self.scroll != before {
                self.shift(before - self.scroll);
                self.hover(cx, mouse, mouse);
            }
            let b = &self.list.base;
            r.scissor_start(b.x, b.y, b.w, b.h);
            self.render_children(cx, r, mouse, delta);
            r.scissor_end();
            if self.scrollbar {
                let [x, y, w, h] = self.handle(&th);
                r.quad(x, y, w, h, th.scrollbar.get(self.focused, self.handle_over));
            }
        } else {
            self.render_children(cx, r, mouse, delta);
        }
    }
    /// `mouseMoved` of the content. What sticks out of the view is not under the mouse.
    fn hover(&mut self, cx: &mut Cx, mouse: [f64; 2], last: [f64; 2]) {
        let over = self.list.base.mouse_over;
        for c in &mut self.list.cells {
            c.widget.mouse_moved(cx, mouse, last);
            if !over {
                super::widget::visit(c.widget.as_mut(), &mut |w| w.base_mut().mouse_over = false);
            }
        }
    }
}
impl Container for View {
    fn cells(&mut self) -> &mut Vec<Cell> {
        &mut self.list.cells
    }
}

impl Widget for View {
    fn base(&self) -> &Base {
        &self.list.base
    }
    fn base_mut(&mut self) -> &mut Base {
        &mut self.list.base
    }
    fn children(&mut self) -> &mut [Cell] {
        &mut self.list.cells
    }
    fn size(&mut self, th: &Theme) {
        self.can_scroll = false;
        self.list.width_remove = 0.0;
        self.list.size_list(th);
        self.actual = self.list.base.h;
        if self.list.base.h > self.max_height {
            self.list.base.h = self.max_height.round();
            self.can_scroll = true;
            if self.scrollbar {
                self.list.width_remove = th.s(6.0) * 2.0;
                self.list.base.w += self.list.width_remove;
            }
            self.scroll = self.scroll.clamp(0.0, (self.actual - self.list.base.h).max(0.0));
            self.target = self.scroll;
        } else {
            self.scroll = 0.0;
            self.target = 0.0;
        }
    }
    fn place(&mut self, th: &Theme) {
        self.list.place_list(th);
        if self.scroll != 0.0 {
            self.shift(-self.scroll);
        }
    }
    fn passes(&self, child: &Base) -> bool {
        self.list.base.mouse_over && self.in_view(child)
    }
    fn takes(&mut self, i: usize) -> bool {
        let w = &mut self.list.cells[i].widget;
        if w.base().hidden {
            return false;
        }
        if w.holds() {
            return true;
        }
        let nested = (w.as_mut() as &mut dyn std::any::Any).is::<View>();
        let w = self.list.cells[i].widget.base();
        self.in_view(w) && (nested || self.list.base.mouse_over)
    }
    fn holds(&mut self) -> bool {
        self.focused || self.list.cells.iter_mut().any(|c| c.widget.holds())
    }
    fn shows(&self, child: &Base) -> bool {
        !self.can_scroll || self.in_view(child)
    }
    fn render(&mut self, cx: &mut Cx, r: &mut Renderer, mouse: [f64; 2], delta: f64) {
        let outer = std::mem::replace(&mut cx.view_over, self.list.base.mouse_over);
        self.draw_view(cx, r, mouse, delta);
        cx.view_over = outer;
    }
    fn mouse_moved(&mut self, cx: &mut Cx, mouse: [f64; 2], last: [f64; 2]) {
        self.list.base.mouse_over = self.list.base.is_over(mouse[0], mouse[1]);
        self.handle_over = false;
        if self.can_scroll && self.scrollbar {
            let [x, y, w, h] = self.handle(&cx.th);
            self.handle_over = mouse[0] >= x && mouse[0] <= x + w && mouse[1] >= y && mouse[1] <= y + h;
        }
        if self.focused {
            let [.., handle_h] = self.handle(&cx.th);
            let before = self.scroll;
            let h = self.list.base.h;
            self.scroll += ((mouse[1] - last[1]) * ((self.actual - handle_h / 2.0) / h)).round();
            self.scroll = self.scroll.clamp(0.0, (self.actual - h).max(0.0));
            self.target = self.scroll;
            if self.scroll != before {
                self.shift(before - self.scroll);
            }
        }
        self.hover(cx, mouse, last);
    }
    fn mouse_pressed(&mut self, cx: &mut Cx, e: &Ev, used: bool) -> bool {
        if self.handle_over && e.button == 0 && !used && !super::doubled() {
            self.focused = true;
            return true;
        }
        self.children_pressed(cx, e, used)
    }
    fn mouse_released(&mut self, cx: &mut Cx, e: &Ev) -> bool {
        self.focused = false;
        for i in 0..self.list.cells.len() {
            if self.takes(i) && self.list.cells[i].widget.mouse_released(cx, e) {
                return true;
            }
        }
        false
    }
    fn scrolled(&mut self, cx: &mut Cx, amount: f64) -> bool {
        for i in 0..self.list.cells.len() {
            if self.takes(i) && self.list.cells[i].widget.scrolled(cx, amount) {
                return true;
            }
        }
        if self.can_scroll && (!self.only_when_over || self.list.base.mouse_over) {
            let max = self.actual - self.list.base.h;
            self.target = (self.target - cx.th.s(amount * 40.0).round()).clamp(0.0, max.max(0.0));
            return self.target > 0.0 && self.target < max;
        }
        false
    }
}

// ---------------------------------------------------------------- section

struct Triangle {
    base: Base,
    rotation: std::rc::Rc<std::cell::Cell<f64>>,
    pressed: bool,
    /// Released: the block it belongs to opens or closes.
    fired: std::rc::Rc<std::cell::Cell<bool>>,
    /// The one of a window, in the background's colour.
    window: bool,
}
impl Widget for Triangle {
    base_impl!();
    fn size(&mut self, th: &Theme) {
        (self.base.w, self.base.h) = (th.text_height(false), th.text_height(false));
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, _: [f64; 2], _: f64) {
        let b = &self.base;
        let c = if self.window { cx.th.background.get(self.pressed, b.mouse_over) } else { cx.th.text.get() };
        r.rotated("triangle", b.x, b.y, b.w, b.h, self.rotation.get(), c);
    }
    fn on_pressed(&mut self, _: &mut Cx, e: &Ev, used: bool) -> bool {
        self.pressed |= self.base.mouse_over && (e.button == 0 || e.button == 1) && !used;
        self.pressed
    }
    fn on_released(&mut self, _: &mut Cx, _: &Ev) -> bool {
        if std::mem::take(&mut self.pressed) {
            self.fired.set(true);
        }
        false
    }
}

/// A titled, collapsible block. Put content in [`Section::content`].
pub struct Section {
    base: Base,
    /// `[0]` the header, `[1]` the content.
    cells: Vec<Cell>,
    expanded: bool,
    anim: f64,
    rotation: std::rc::Rc<std::cell::Cell<f64>>,
    fired: std::rc::Rc<std::cell::Cell<bool>>,
    /// Between the header and the content.
    pub spacing: f64,
    on_toggle: Box<dyn FnMut(bool)>,
}

pub fn section(title: &str, expanded: bool, content: impl Widget, on_toggle: impl FnMut(bool) + 'static) -> Section {
    section_with(title, expanded, None, content, on_toggle)
}

/// `theme.section(title, expanded, headerWidget)`
pub fn section_with(
    title: &str,
    expanded: bool,
    header_widget: Option<Box<dyn Widget>>,
    content: impl Widget,
    on_toggle: impl FnMut(bool) + 'static,
) -> Section {
    let rotation = std::rc::Rc::new(std::cell::Cell::new(0.0));
    let mut header = HList::default();
    header.add(controls::separator(title)).expand_x();
    header.cells.extend(header_widget.map(Cell::new));
    let fired = std::rc::Rc::new(std::cell::Cell::new(false));
    header.add(Triangle { base: Base::default(), rotation: rotation.clone(), pressed: false, fired: fired.clone(), window: false });
    let mut h = Cell::new(Box::new(header));
    h.expand_x();
    let mut c = Cell::new(Box::new(content));
    c.expand_x().pad_h(6.0);
    Section {
        base: Base::default(),
        cells: vec![h, c],
        expanded,
        anim: if expanded { 1.0 } else { 0.0 },
        rotation,
        fired,
        spacing: 3.0,
        on_toggle: Box::new(on_toggle),
    }
}

impl Section {
    fn toggle(&mut self) {
        self.expanded = !self.expanded;
        (self.on_toggle)(self.expanded);
    }
    /// Made closed, then `setExpanded(true)`: it opens before the eyes.
    pub fn from_closed(&mut self) {
        self.anim = 0.0;
    }
    fn header_h(&self) -> f64 {
        self.cells[0].widget.base().h
    }
}

impl Widget for Section {
    base_impl!();
    fn children(&mut self) -> &mut [Cell] {
        &mut self.cells
    }
    fn size(&mut self, th: &Theme) {
        let w = self.cells.iter().map(|c| c.widget.base().w + th.s(c.pad[1] + c.pad[3])).fold(0.0, f64::max);
        let head = self.header_h();
        let full = head + th.s(self.spacing) + self.cells[1].widget.base().h;
        (self.base.w, self.base.h) = (w, (full - head) * self.anim + head);
    }
    fn place(&mut self, th: &Theme) {
        let mut y = self.base.y;
        for c in &mut self.cells {
            let (l, rr) = (th.s(c.pad[3]), th.s(c.pad[1]));
            c.x = self.base.x + l;
            c.y = y;
            c.w = self.base.w - l - rr;
            c.h = c.widget.base().h;
            c.align(th);
            y += c.h + th.s(self.spacing);
        }
    }
    fn passes(&self, child: &Base) -> bool {
        self.expanded || child.y < self.base.y + self.header_h()
    }
    fn shows(&self, child: &Base) -> bool {
        self.anim > 0.0 || child.y < self.base.y + self.header_h()
    }
    fn render(&mut self, cx: &mut Cx, r: &mut Renderer, mouse: [f64; 2], delta: f64) {
        let before = self.anim;
        self.anim = (self.anim + if self.expanded { delta } else { -delta } * 14.0).clamp(0.0, 1.0);
        cx.dirty |= before != self.anim;
        self.rotation.set((1.0 - self.anim) * -90.0);
        let scissor = self.anim != 1.0 && (self.anim != 0.0 || self.expanded);
        if scissor {
            let head = self.header_h();
            r.scissor_start(self.base.x, self.base.y, self.base.w, (self.base.h - head) * self.anim + head);
        }
        self.render_children(cx, r, mouse, delta);
        if scissor {
            r.scissor_end();
        }
    }
    fn on_pressed(&mut self, _: &mut Cx, e: &Ev, used: bool) -> bool {
        let b = &self.base;
        if !used && !super::doubled() && e.button == 0 && e.x >= b.x && e.x <= b.x + b.w && e.y >= b.y && e.y <= b.y + self.header_h() {
            self.toggle();
            return true;
        }
        false
    }
    fn mouse_released(&mut self, cx: &mut Cx, e: &Ev) -> bool {
        for i in 0..self.cells.len() {
            if self.takes(i) && self.cells[i].widget.mouse_released(cx, e) {
                return true;
            }
        }
        if self.fired.take() {
            self.toggle();
        }
        false
    }
}

// ---------------------------------------------------------------- window

pub struct Window {
    base: Base,
    /// `[0]` the header, `[1]` the view.
    cells: Vec<Cell>,
    id: Option<String>,
    expanded: bool,
    anim: f64,
    rotation: std::rc::Rc<std::cell::Cell<f64>>,
    fired: std::rc::Rc<std::cell::Cell<bool>>,
    dragging: bool,
    dragged: bool,
    moved: Option<[f64; 2]>,
    spacing: f64,
    win: [f64; 2],
}

/// The header of a window: its parts in a list when there is an icon, else on top of each other.
struct Header {
    base: Base,
    cells: Vec<Cell>,
}
impl Widget for Header {
    base_impl!();
    fn children(&mut self) -> &mut [Cell] {
        &mut self.cells
    }
    fn size(&mut self, th: &Theme) {
        let (mut w, mut h) = (0.0f64, 0.0f64);
        let stacked = self.cells.len() > 1;
        for (i, c) in self.cells.iter().enumerate() {
            let mut cw = c.widget.base().w + th.s(c.pad[1] + c.pad[3]);
            if stacked && i == 1 {
                cw *= 2.0;
            }
            w += cw;
            h = h.max(c.widget.base().h + th.s(c.pad[0] + c.pad[2]));
        }
        (self.base.w, self.base.h) = (w, h);
    }
}

pub struct WindowSpec<'a> {
    pub title: &'a str,
    pub id: Option<&'a str>,
    /// Item shown before the title.
    pub icon: Option<&'a str>,
    /// A favorite toggle before the title (the module screen).
    pub lead: Option<controls::Favorite>,
    pub padding: f64,
    pub spacing: f64,
    /// Window size, for keeping a saved place on screen.
    pub win: [f64; 2],
}

pub fn window(th: &Theme, spec: WindowSpec<'_>, view: View) -> Window {
    let rotation = std::rc::Rc::new(std::cell::Cell::new(0.0));
    let fired = std::rc::Rc::new(std::cell::Cell::new(false));
    let mut title = Cell::new(Box::new(controls::label(spec.title).title()));
    title.expand_cell_x().center_x().pad(4.0);
    let mut tri = Cell::new(Box::new(Triangle { base: Base::default(), rotation: rotation.clone(), pressed: false, fired: fired.clone(), window: true }));
    tri.pad(4.0).right().center_y();
    let mut header = Header { base: Base::default(), cells: Vec::new() };
    let lead: Option<Cell> = match (spec.icon, spec.lead) {
        (Some(id), _) => {
            let mut c = Cell::new(Box::new(controls::item(id)));
            c.pad(2.0);
            Some(c)
        }
        (None, Some(f)) => Some(Cell::new(Box::new(f))),
        (None, None) => None,
    };
    match lead {
        Some(c) => {
            let mut list = HList { spacing: 0.0, ..HList::default() };
            list.cells = vec![c, title, tri];
            let mut lc = Cell::new(Box::new(list));
            lc.expand_x();
            header.cells.push(lc);
        }
        None => header.cells = vec![title, tri],
    }
    let mut h = Cell::new(Box::new(header));
    h.expand_widget_x();
    let mut v = Cell::new(Box::new(view));
    v.expand_x().pad(spec.padding);
    let id = spec.id.map(str::to_owned);
    let expanded = id.as_deref().is_none_or(|i| th.window(i).get().expanded);
    Window {
        base: Base::default(),
        cells: vec![h, v],
        id,
        expanded,
        anim: if expanded { 1.0 } else { 0.0 },
        rotation,
        fired,
        dragging: false,
        dragged: false,
        moved: None,
        spacing: spec.spacing,
        win: spec.win,
    }
}

impl Window {
    fn header_h(&self) -> f64 {
        self.cells[0].widget.base().h
    }
    fn configure(&self, th: &Theme, f: impl FnOnce(&mut super::theme::WindowConfig)) {
        if let Some(id) = &self.id {
            let cell = th.window(id);
            let mut c = cell.get();
            f(&mut c);
            cell.set(c);
        }
    }
    fn toggle(&mut self, th: &Theme) {
        self.expanded = !self.expanded;
        let e = self.expanded;
        self.configure(th, |c| c.expanded = e);
    }
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }
    pub fn set_expanded(&mut self, th: &Theme, expanded: bool) {
        if self.expanded != expanded {
            self.toggle(th);
        }
    }
    /// Where the window puts itself: its saved place, or where it was dragged, kept on screen.
    fn settle(&mut self, th: &Theme) {
        let win = self.win;
        let mut pos = [self.base.x, self.base.y];
        if let Some(id) = &self.id {
            let c = th.window(id).get();
            for (i, v) in [c.x, c.y].into_iter().enumerate() {
                if v != -1.0 {
                    pos[i] = v.min(win[i] - if i == 0 { self.base.w } else { self.base.h });
                }
            }
        }
        if let Some(m) = self.moved {
            pos = m;
        }
        (self.base.x, self.base.y) = (pos[0].round(), pos[1].round());
    }
}

impl Widget for Window {
    base_impl!();
    fn children(&mut self) -> &mut [Cell] {
        &mut self.cells
    }
    fn calculate_positions(&mut self, th: &Theme) {
        self.settle(th);
        self.base.x = self.base.x.round();
        self.base.y = self.base.y.round();
        self.place(th);
        for c in &mut self.cells {
            c.widget.calculate_positions(th);
        }
    }
    fn size(&mut self, th: &Theme) {
        let w = self.cells.iter().map(|c| c.widget.base().w + th.s(c.pad[1] + c.pad[3])).fold(0.0, f64::max);
        let head = self.header_h();
        let body = &self.cells[1];
        let full = head + th.s(self.spacing) + body.widget.base().h + th.s(body.pad[0] + body.pad[2]);
        // closed ones keep their height: it decides where they stay in the window
        (self.base.w, self.base.h) = (w, full);
    }
    fn place(&mut self, th: &Theme) {
        let mut y = self.base.y;
        for (i, c) in self.cells.iter_mut().enumerate() {
            let p = c.pad.map(|v| th.s(v));
            if i > 0 {
                y += th.s(self.spacing);
            }
            y += p[0];
            c.x = self.base.x + p[3];
            c.y = y;
            c.w = self.base.w - p[3] - p[1];
            c.h = c.widget.base().h;
            c.align(th);
            y += c.h + p[2];
        }
    }
    fn passes(&self, child: &Base) -> bool {
        self.expanded || child.y < self.base.y + self.header_h()
    }
    fn shows(&self, child: &Base) -> bool {
        self.expanded || self.anim > 0.0 || child.y < self.base.y + self.header_h()
    }
    fn render(&mut self, cx: &mut Cx, r: &mut Renderer, mouse: [f64; 2], delta: f64) {
        self.tick_tooltip(cx, r, mouse, delta);
        let th = cx.th.clone();
        self.anim = (self.anim + if self.expanded { delta } else { -delta } * 14.0).clamp(0.0, 1.0);
        self.rotation.set((1.0 - self.anim) * -90.0);
        let head = self.header_h();
        let (x, y, w, h) = (self.base.x, self.base.y, self.base.w, self.base.h);
        let scissor = self.anim != 1.0 && (self.anim != 0.0 || self.expanded);
        if scissor {
            r.scissor_start(x, y, w, (h - head) * self.anim + head);
        }
        if self.expanded || self.anim > 0.0 {
            match th.round() {
                0.0 => r.quad(x, y + head, w, h - head, th.background.get(false, false)),
                n => r.rounded(x, y + head / 2.0, w, h - head / 2.0, th.background.get(false, false), n, false),
            }
        }
        r.rounded(x, y, w, head, th.accent.get(), th.round(), true);
        self.render_children(cx, r, mouse, delta);
        if scissor {
            r.scissor_end();
        }
    }
    fn mouse_moved(&mut self, cx: &mut Cx, mouse: [f64; 2], last: [f64; 2]) {
        for c in &mut self.cells {
            c.widget.mouse_moved(cx, mouse, last);
        }
        self.base.mouse_over = self.base.is_over(mouse[0], mouse[1]);
        if self.dragging && (mouse[0] != last[0] || mouse[1] != last[1]) {
            self.translate(mouse[0] - last[0], mouse[1] - last[1]);
            let (x, y) = (self.base.x, self.base.y);
            self.moved = Some([x, y]);
            self.configure(&cx.th, |c| (c.x, c.y) = (x, y));
            self.dragged = true;
        }
    }
    fn on_pressed(&mut self, cx: &mut Cx, e: &Ev, used: bool) -> bool {
        let b = &self.base;
        let over_header = e.x >= b.x && e.x <= b.x + b.w && e.y >= b.y && e.y <= b.y + self.header_h();
        if !over_header || used || super::doubled() {
            return false;
        }
        if e.button == 1 {
            let th = cx.th.clone();
            self.toggle(&th);
        } else {
            self.dragging = true;
            self.dragged = false;
        }
        true
    }
    fn mouse_released(&mut self, cx: &mut Cx, e: &Ev) -> bool {
        let th = cx.th.clone();
        if std::mem::take(&mut self.dragging) && !self.dragged {
            self.toggle(&th);
        }
        self.cells[0].widget.mouse_released(cx, e);
        if self.fired.take() {
            self.toggle(&th);
            return false;
        }
        self.expanded && self.cells[1].widget.mouse_released(cx, e)
    }
}
