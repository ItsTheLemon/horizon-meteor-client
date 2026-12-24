//! `WTextBox` and the editors built on it (`WIntEdit`, `WDoubleEdit`, `WBlockPosEdit`).
use super::controls::{self, background};
use super::render::Renderer;
use super::theme::{Col, Theme};
use super::widget::*;
use std::cell::{Cell as Value, RefCell};
use std::rc::Rc;

/// Cmd on macOS, Ctrl elsewhere.
pub const CTRL: u32 = if cfg!(target_os = "macos") { 8 } else { 2 };
/// The modifier that jumps to the start or end, and the one that jumps by word.
const LINE: u32 = if cfg!(target_os = "windows") { 4 } else if cfg!(target_os = "macos") { 8 } else { 2 };
const WORD: u32 = if cfg!(target_os = "windows") { 2 } else { 4 };
const SHIFT: u32 = 1;

/// `Input.modsMatch`: these modifiers and no others, whatever the lock keys do.
pub fn mods_match(mods: u32, wanted: u32) -> bool {
    mods & 15 == wanted
}

type Text = Box<dyn FnMut(&mut Cx, &str)>;
pub type CharFilter = fn(&str, usize, char) -> bool;

/// `StarscriptTextBoxRenderer`.
#[derive(Default)]
struct Script {
    sections: Vec<(String, Col)>,
    last: Option<String>,
}

impl Script {
    fn sections(&mut self, th: &Theme, text: &str) -> &[(String, Col)] {
        if self.last.as_deref() == Some(text) {
            return &self.sections;
        }
        self.last = Some(text.to_owned());
        self.sections.clear();
        let chars: Vec<char> = text.chars().collect();
        let part = |a: usize, b: usize| chars[a..b].iter().collect::<String>();
        let plain = th.starscript[0].get();
        let mut start = 0;
        for (kind, a, b) in crate::starscript::parser::semantic_tokens(text) {
            if start != a {
                self.sections.push((part(start, a), plain));
            }
            let text = part(a, b);
            let color = token_color(th, kind, &text);
            self.sections.push((text, color));
            start = b;
        }
        if start < chars.len() {
            self.sections.push((part(start, chars.len()), plain));
        }
        &self.sections
    }
}

fn token_color(th: &Theme, kind: crate::starscript::parser::Semantic, text: &str) -> Col {
    use crate::starscript::parser::Semantic::*;
    let i = match kind {
        Identifier => 0,
        Brace => 1,
        Paren => 2,
        Dot => 3,
        Comma => 4,
        Operator => 5,
        String => 6,
        Number => 7,
        Keyword => 8,
        Map => 9,
        Section => {
            let n = text.strip_prefix('#').unwrap_or(text).parse();
            return n.map_or_else(|_| th.starscript[0].get(), crate::hud::text::section_color);
        }
        Error => return Col::new(225, 25, 25),
    };
    th.starscript[i].get()
}

/// The completions shown under the box: all of them, the first one shown and the selected one of those.
struct Completions {
    all: Vec<String>,
    start: usize,
    selected: usize,
    x: f64,
}
impl Completions {
    fn shown(&self) -> &[String] {
        &self.all[self.start..(self.start + 6).min(self.all.len())]
    }
    fn width(&self, th: &Theme) -> f64 {
        self.shown().iter().map(|c| th.text_width(c, false)).fold(0.0, f64::max) + th.s(4.0) * 2.0
    }
}

pub struct TextBox {
    pub base: Base,
    get: Box<dyn Fn() -> String>,
    change: Text,
    unfocus: Text,
    pub filter: CharFilter,
    pub placeholder: String,
    /// The module search field (Ctrl+F).
    pub search: bool,
    /// Set by an editor to take the text from its source again.
    pub stale: Rc<Value<bool>>,
    /// Set by a button to focus the box (`setFocused(true)`).
    pub refocus: Rc<Value<bool>>,
    script: Option<Script>,
    seen: String,
    text: Vec<char>,
    cursor: usize,
    selection: [usize; 2],
    before_selection: usize,
    text_start: f64,
    focused: bool,
    was_focused: bool,
    selecting: bool,
    double_click: bool,
    cursor_visible: bool,
    timer: f64,
    anim: f64,
    completions: Option<Completions>,
}

pub fn text_box(get: impl Fn() -> String + 'static, change: impl FnMut(&mut Cx, &str) + 'static) -> TextBox {
    let seen = get();
    TextBox {
        base: Base::default(),
        text: seen.chars().collect(),
        seen,
        get: Box::new(get),
        change: Box::new(change),
        unfocus: Box::new(|_, _| {}),
        filter: |_, _, _| true,
        placeholder: String::new(),
        search: false,
        stale: Rc::default(),
        refocus: Rc::default(),
        script: None,
        cursor: 0,
        selection: [0; 2],
        before_selection: 0,
        text_start: 0.0,
        focused: false,
        was_focused: false,
        selecting: false,
        double_click: false,
        cursor_visible: false,
        timer: 0.0,
        anim: 0.0,
        completions: None,
    }
}

impl TextBox {
    pub fn on_unfocus(mut self, f: impl FnMut(&mut Cx, &str) + 'static) -> Self {
        self.unfocus = Box::new(f);
        self
    }
    /// `setFocused(true)`, on a box that is being built.
    pub fn focused(mut self) -> Self {
        self.focused = true;
        self.was_focused = true;
        self.cursor_visible = true;
        self
    }
    /// The Starscript renderer: coloured code and completions.
    pub fn starscript(mut self) -> Self {
        self.script = Some(Script::default());
        self
    }
    /// `setFocused(true); setCursorMax()`.
    pub fn focus_end(&mut self) {
        self.reset_selection();
        self.focused = true;
        self.was_focused = true;
        self.blink();
        self.cursor = self.text.len();
    }
    fn string(&self) -> String {
        self.text.iter().collect()
    }
    /// Follows `set(..)` from outside and focus changes made by the screen.
    fn sync(&mut self, cx: &mut Cx) {
        if self.refocus.replace(false) {
            self.focus_end();
        }
        if self.was_focused != self.focused {
            if self.was_focused {
                self.was_focused = false;
                self.lost_focus(cx);
            } else {
                self.focus_end();
            }
        }
        if self.focused {
            crate::gui::text_box_focused();
        }
        let v = (self.get)();
        if v != self.seen || self.stale.replace(false) {
            if v != self.string() {
                self.text = v.chars().collect();
                self.cursor = self.cursor.min(self.text.len());
                self.reset_selection();
                self.cursor_changed(cx);
            }
            self.seen = v;
        }
    }
    fn lost_focus(&mut self, cx: &mut Cx) {
        let s = self.string();
        (self.unfocus)(cx, &s);
        self.seen = (self.get)();
        self.reset_selection();
    }
    fn blink(&mut self) {
        self.cursor_visible = true;
        self.timer = 0.0;
        self.anim = if self.focused { 1.0 } else { 0.0 };
    }
    fn run_action(&mut self, cx: &mut Cx) {
        self.cursor_changed(cx);
        let s = self.string();
        (self.change)(cx, &s);
        self.seen = (self.get)();
    }
    fn width_to(&self, th: &Theme, n: usize) -> f64 {
        th.text_width(&self.text[..n.min(self.text.len())].iter().collect::<String>(), false)
    }
    fn cursor_changed(&mut self, cx: &mut Cx) {
        let th = cx.th.clone();
        let max = self.base.w - th.pad() * 2.0;
        self.text_start = self.text_start.min(self.width_to(&th, self.cursor.saturating_sub(2)));
        self.text_start = self.text_start.max(self.width_to(&th, self.cursor + 2) - max);
        self.text_start = self.text_start.clamp(0.0, (self.width_to(&th, self.text.len()) - max).max(0.0));
        self.blink();
        self.completions = None;
        if self.script.is_some() {
            let mut all = Vec::new();
            let globals = crate::starscript::meteor::ss();
            crate::starscript::completions(&self.string(), self.cursor, &globals, cx.host, &mut |name, function| {
                all.push(if function { format!("{name}(") } else { name.to_owned() });
            });
            all.sort_by_key(|c| c.to_lowercase());
            if !all.is_empty() {
                self.completions = Some(Completions { all, start: 0, selected: 0, x: 0.0 });
                self.place_completions(&th);
            }
        }
    }
    fn place_completions(&mut self, th: &Theme) {
        let x = self.base.x - th.pad() * 2.0 + self.width_to(th, self.cursor) - self.text_start;
        let Some(c) = &mut self.completions else { return };
        c.x = x.min(self.base.x + self.base.w - c.width(th)).max(self.base.x);
    }
    fn reset_selection(&mut self) {
        self.selection = [self.cursor; 2];
    }
    fn selected(&self) -> bool {
        self.cursor != self.selection[0] || self.cursor != self.selection[1]
    }
    fn clear_selection(&mut self, cx: &mut Cx) {
        let [a, b] = self.selection;
        if a == b {
            return;
        }
        self.text.drain(a..b);
        self.cursor = a;
        self.selection[1] = a;
        self.run_action(cx);
    }
    /// The character whose place is nearest to the mouse.
    fn nearest(&self, th: &Theme, mx: f64) -> usize {
        let x = mx - self.base.x + self.text_start - th.pad();
        let mut best = (f64::MAX, self.text.len());
        for i in 0..=self.text.len() {
            let d = (self.width_to(th, i) - x).abs();
            if d < best.0 {
                best = (d, i);
            }
        }
        best.1
    }
    fn to_next_space(&self, left: bool, from: usize) -> usize {
        let (mut count, mut had) = (0, false);
        let mut i = from as isize;
        while if left { i >= 0 } else { i < self.text.len() as isize } {
            let j = if left { i - 1 } else { i };
            i += if left { -1 } else { 1 };
            if j >= self.text.len() as isize {
                continue;
            }
            if j < 0 {
                break;
            }
            let space = self.text[j as usize].is_whitespace();
            if had && space {
                break;
            }
            had |= !space;
            count += 1;
        }
        count
    }
    fn copy(&self, cx: &Cx) {
        let [a, b] = self.selection;
        cx.host.set_clipboard_text(&self.text[a..b].iter().collect::<String>());
    }
    fn complete(&mut self, cx: &mut Cx) {
        let Some(c) = &self.completions else { return };
        let mut completion: Vec<char> = c.shown()[c.selected].chars().collect();
        let before = &self.text[..self.cursor];
        for i in 0..completion.len().saturating_sub(1) {
            let n = completion.len() - i - 1;
            if before.ends_with(&completion[..n]) {
                completion.drain(..n);
                break;
            }
        }
        let mut insert = completion.clone();
        if completion.last() == Some(&'(') {
            insert.push(')');
        }
        self.text.splice(self.cursor..self.cursor, insert);
        self.cursor += completion.len();
        self.reset_selection();
        self.run_action(cx);
    }
    fn paste(&mut self, cx: &mut Cx) {
        self.clear_selection(cx);
        let mut added = 0;
        for c in cx.host.clipboard_text().unwrap_or_default().chars() {
            if (self.filter)(&self.string(), self.cursor, c) {
                self.text.insert(self.cursor + added, c);
                added += 1;
            }
        }
        self.cursor += added;
        self.reset_selection();
        if added > 0 {
            self.run_action(cx);
        }
    }
    fn left(&mut self, cx: &mut Cx) {
        let is = |m| mods_match(cx.mods, m);
        let [a, b] = self.selection;
        if self.cursor > 0 {
            if is(WORD) {
                self.cursor -= self.to_next_space(true, self.cursor);
                self.reset_selection();
            } else if is(LINE) {
                self.cursor = 0;
                self.reset_selection();
            } else if is(WORD | SHIFT) {
                let from_end = self.cursor == b && self.cursor != a;
                self.cursor -= self.to_next_space(true, self.cursor);
                if !from_end {
                    self.selection[0] = self.cursor;
                } else if self.cursor >= a {
                    self.selection[1] = self.cursor;
                } else {
                    self.selection = [self.cursor, a];
                }
            } else if is(LINE | SHIFT) {
                if self.cursor == b && self.cursor != a {
                    self.selection[1] = a;
                }
                self.selection[0] = 0;
                self.cursor = 0;
            } else if is(SHIFT) {
                let end = usize::from(self.cursor == b && self.cursor != a);
                self.cursor -= 1;
                self.selection[end] = self.cursor;
            } else {
                if self.cursor == b && self.cursor != a {
                    self.cursor = a;
                } else if !(self.cursor == a && self.cursor != b) {
                    self.cursor -= 1;
                }
                self.reset_selection();
            }
            self.cursor_changed(cx);
        } else if a != b && a == 0 && is(0) {
            self.cursor = 0;
            self.reset_selection();
            self.cursor_changed(cx);
        }
    }
    fn right(&mut self, cx: &mut Cx) {
        let is = |m| mods_match(cx.mods, m);
        let [a, b] = self.selection;
        let n = self.text.len();
        if self.cursor < n {
            if is(WORD) {
                self.cursor += self.to_next_space(false, self.cursor);
                self.reset_selection();
            } else if is(LINE) {
                self.cursor = n;
                self.reset_selection();
            } else if is(WORD | SHIFT) {
                let from_start = self.cursor == a && self.cursor != b;
                self.cursor += self.to_next_space(false, self.cursor);
                if !from_start {
                    self.selection[1] = self.cursor;
                } else if self.cursor <= b {
                    self.selection[0] = self.cursor;
                } else {
                    self.selection = [b, self.cursor];
                }
            } else if is(LINE | SHIFT) {
                if self.cursor == a && self.cursor != b {
                    self.selection[0] = b;
                }
                self.cursor = n;
                self.selection[1] = n;
            } else if is(SHIFT) {
                let end = usize::from(!(self.cursor == a && self.cursor != b));
                self.cursor += 1;
                self.selection[end] = self.cursor;
            } else {
                if self.cursor == a && self.cursor != b {
                    self.cursor = b;
                } else if !(self.cursor == b && self.cursor != a) {
                    self.cursor += 1;
                }
                self.reset_selection();
            }
            self.cursor_changed(cx);
        } else if a != b && b == n && is(0) {
            self.cursor = n;
            self.reset_selection();
            self.cursor_changed(cx);
        }
    }
    /// Backspace (`left`) and delete.
    fn erase(&mut self, cx: &mut Cx, left: bool) {
        if self.selected() {
            return self.clear_selection(cx);
        }
        let room = if left { self.cursor } else { self.text.len() - self.cursor };
        if room == 0 {
            return;
        }
        let count = if mods_match(cx.mods, LINE) {
            room
        } else if mods_match(cx.mods, WORD) {
            self.to_next_space(left, self.cursor)
        } else {
            1
        };
        if left {
            self.cursor -= count;
        }
        self.text.drain(self.cursor..self.cursor + count);
        if left {
            self.reset_selection();
        }
        self.run_action(cx);
    }
}

impl Widget for TextBox {
    base_impl!();
    fn size(&mut self, th: &Theme) {
        let s = th.pad() + th.text_height(false) + th.pad();
        (self.base.w, self.base.h) = (s, s);
    }
    fn holds(&mut self) -> bool {
        self.focused
    }
    fn focus(&mut self) -> Option<&mut bool> {
        Some(&mut self.focused)
    }
    fn on_pressed(&mut self, cx: &mut Cx, e: &Ev, used: bool) -> bool {
        self.sync(cx);
        if !self.base.mouse_over || used {
            if self.focused {
                self.focused = false;
                self.was_focused = false;
                self.lost_focus(cx);
            }
            return false;
        }
        if e.button == 1 {
            if !self.text.is_empty() {
                self.text.clear();
                self.cursor = 0;
                self.reset_selection();
                self.run_action(cx);
            }
        } else if e.button == 0 {
            self.selecting = true;
            self.cursor = self.nearest(&cx.th, e.x);
            if super::doubled() && self.cursor == self.before_selection {
                self.double_click = true;
                let at = self.cursor;
                self.selection = [at - self.to_next_space(true, at), at + self.to_next_space(false, at)];
                self.cursor = self.selection[1];
                return true;
            }
            self.before_selection = self.cursor;
            self.reset_selection();
            self.cursor_changed(cx);
        }
        let first = !self.focused;
        self.focused = true;
        self.was_focused = true;
        self.reset_selection();
        if first {
            self.blink();
        }
        true
    }
    fn mouse_moved(&mut self, cx: &mut Cx, mouse: [f64; 2], last: [f64; 2]) {
        self.base.mouse_over = self.base.is_over(mouse[0], mouse[1]);
        if !self.selecting || mouse == last {
            return;
        }
        let best = self.nearest(&cx.th, mouse[0]);
        if !self.double_click {
            // Java walks to the nearest character and moves the ends on its way
            for i in 0..=best {
                self.cursor = i;
                if i < self.before_selection {
                    self.selection[0] = i;
                } else if i > self.before_selection {
                    self.selection[1] = i;
                } else {
                    self.reset_selection();
                }
            }
            return;
        }
        let [a, b] = self.selection;
        if best < a {
            self.selection[0] = best - self.to_next_space(true, best);
            self.cursor = self.selection[0];
        } else if best > b {
            self.selection[1] = best + self.to_next_space(false, best);
            self.cursor = self.selection[1];
        } else if self.cursor == a {
            let right = self.to_next_space(false, self.cursor);
            if best > self.cursor + right {
                self.cursor += right + 1;
                self.selection[0] = self.cursor;
                if self.cursor <= self.before_selection
                    && self.cursor + self.to_next_space(false, self.cursor) >= self.before_selection
                {
                    self.cursor = self.selection[1];
                }
            }
        } else if self.cursor == b {
            let left = self.to_next_space(true, self.cursor);
            if best + left < self.cursor {
                self.cursor = (self.cursor - left).saturating_sub(1);
                self.selection[1] = self.cursor;
            }
        }
    }
    fn on_released(&mut self, _: &mut Cx, _: &Ev) -> bool {
        self.selecting = false;
        self.double_click = false;
        let [a, b] = self.selection;
        if a < self.before_selection && self.before_selection == b {
            self.cursor = a;
        } else if b > self.before_selection && self.before_selection == a {
            self.cursor = b;
        }
        false
    }
    fn key_pressed(&mut self, cx: &mut Cx, key: &str, repeat: bool) -> bool {
        self.sync(cx);
        if !self.focused {
            return false;
        }
        let ctrl = mods_match(cx.mods, CTRL);
        let key = key.strip_prefix("key.keyboard.").unwrap_or(key);
        if !repeat {
            match key {
                "c" if ctrl => {
                    if self.selected() {
                        self.copy(cx);
                    }
                    return true;
                }
                "x" if ctrl => {
                    if self.selected() {
                        self.copy(cx);
                        self.clear_selection(cx);
                    }
                    return true;
                }
                "a" if ctrl => {
                    self.cursor = self.text.len();
                    self.selection = [0, self.cursor];
                }
                "a" if mods_match(cx.mods, CTRL | SHIFT) => self.reset_selection(),
                "enter" | "keypad.enter" => {
                    self.focused = false;
                    self.was_focused = false;
                    self.lost_focus(cx);
                    return true;
                }
                "tab" if self.completions.is_some() => {
                    self.complete(cx);
                    return true;
                }
                _ => {}
            }
        }
        match key {
            "v" if ctrl => self.paste(cx),
            "backspace" => self.erase(cx, true),
            "delete" => self.erase(cx, false),
            "left" => self.left(cx),
            "right" => self.right(cx),
            "down" if self.completions.is_some() => {
                let c = self.completions.as_mut().unwrap();
                if c.selected != 5.min(c.all.len() - 1) {
                    c.selected += 1;
                } else if c.start + 6 < c.all.len() {
                    c.start += 1;
                    self.place_completions(&cx.th.clone());
                }
            }
            "up" if self.completions.is_some() => {
                let c = self.completions.as_mut().unwrap();
                if c.selected > 0 {
                    c.selected -= 1;
                } else if c.start > 0 {
                    c.start -= 1;
                    self.place_completions(&cx.th.clone());
                }
            }
            _ => return false,
        }
        true
    }
    fn char_typed(&mut self, cx: &mut Cx, ch: char) -> bool {
        self.sync(cx);
        if !self.focused || !(self.filter)(&self.string(), self.cursor, ch) {
            return false;
        }
        self.clear_selection(cx);
        self.text.insert(self.cursor, ch);
        self.cursor += 1;
        self.reset_selection();
        self.run_action(cx);
        true
    }
    fn draw(&mut self, cx: &mut Cx, r: &mut Renderer, _: [f64; 2], delta: f64) {
        self.sync(cx);
        let th = cx.th.clone();
        if self.timer >= 1.0 {
            self.cursor_visible = !self.cursor_visible;
            self.timer = 0.0;
        } else {
            self.timer += delta * 1.75;
        }
        let (x0, y0, w0, h0) = (self.base.x, self.base.y, self.base.w, self.base.h);
        background(&th, r, &Base { mouse_over: false, x: x0, y: y0, w: w0, h: h0, ..Base::default() }, false);
        let (pad, h) = (th.pad(), th.text_height(false));
        let (x, y) = (x0 + pad - self.text_start, y0 + pad);
        r.scissor_start(x0 + pad, y, w0 - pad * 2.0, h0 - pad * 2.0);
        let (text, color) = if !self.text.is_empty() {
            (self.string(), th.text.get())
        } else {
            (self.placeholder.clone(), th.placeholder.get())
        };
        if let Some(script) = &mut self.script {
            let mut at = x;
            for (part, c) in script.sections(&th, &text) {
                r.text(&th, part, at, y, *c, false);
                at += th.text_width(part, false);
            }
        } else if !text.is_empty() {
            r.text(&th, &text, x, y, color, false);
        }
        if self.focused && self.selected() {
            let (l, rr) = (self.width_to(&th, self.selection[0]), self.width_to(&th, self.selection[1]));
            r.quad(x + l, y, rr - l, h, th.text_highlight.get());
        }
        let on = self.focused && self.cursor_visible;
        self.anim = (self.anim + if on { delta * 10.0 } else { -delta * 10.0 }).clamp(0.0, 1.0);
        if on || self.anim > 0.0 {
            let c = th.text.get();
            r.quad(x + self.width_to(&th, self.cursor), y, th.s(1.0), h, c.with_alpha((c.a as f64 * self.anim) as i32));
        }
        r.scissor_end();

        if let Some(c) = self.completions.as_ref().filter(|_| self.focused) {
            let (x, y, w) = (c.x, y0 + h0, c.width(&th));
            let (items, selected) = (c.shown().to_vec(), c.selected);
            r.overlay(move |r| {
                let (pad, gap, s) = (th.s(4.0), th.s(3.0), th.s(2.0));
                let n = items.len() as f64;
                let height = h * n + gap * (n - 1.0) + pad;
                let (outline, back) = (th.outline.0.get(), th.background.0.get());
                r.quad(x, y, w, height, back.with_alpha((back.a + back.a / 2).min(255)));
                r.quad(x, y + height - s, w, s, outline);
                r.quad(x, y, s, height - s, outline);
                r.quad(x + w - s, y, s, height - s, outline);
                for (i, text) in items.iter().enumerate() {
                    let y = y + (h + gap) * i as f64;
                    r.text(&th, text, x + pad, y, th.text.get(), false);
                    if i == selected {
                        r.quad(x + pad, y, w - pad * 2.0, h, Col::rgba(255, 255, 255, 15));
                    }
                }
            });
        }
    }
}

fn int_filter(text: &str, at: usize, c: char) -> bool {
    if c == '-' && !text.contains('-') && at == 0 {
        return true;
    }
    c.is_numeric() && format!("{text}{c}").parse::<i32>().is_ok()
}
fn decimal_filter(text: &str, at: usize, c: char) -> bool {
    if (c == '-' && !text.contains('-') && at == 0) || (c == '.' && text.is_empty()) {
        return true;
    }
    ((c == '.' && !text.contains('.')) || c.is_numeric()) && format!("{text}{c}").parse::<f64>().is_ok()
}
/// `WBlockPosEdit.filter`
fn coordinate_filter(text: &str, _: usize, c: char) -> bool {
    (c == '-' && text.is_empty()) || (c.is_numeric() && format!("{text}{c}").parse::<i32>().is_ok())
}
/// `Utils.fileNameFilter`
pub fn file_name_filter(_: &str, _: usize, c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' ')
}
/// `Utils.ipFilter`
pub fn ip_filter(text: &str, _: usize, c: char) -> bool {
    !(text.contains(':') && c == ':') && (c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
}

pub struct Number {
    pub min: f64,
    pub max: f64,
    pub slider_min: f64,
    pub slider_max: f64,
    /// `None` for integers.
    pub places: Option<usize>,
    pub no_slider: bool,
    /// `actionOnRelease` instead of `action`: the setting only hears of a slider drag when it ends.
    pub on_release: bool,
}

/// `WIntEdit` / `WDoubleEdit`. `set` says whether the value was taken.
pub fn number_edit(n: Number, get: impl Fn() -> f64 + 'static, set: impl Fn(f64) -> bool + 'static) -> HList {
    struct Edit {
        get: Box<dyn Fn() -> f64>,
        set: Box<dyn Fn(f64) -> bool>,
        value: Value<f64>,
        seen: Value<f64>,
        stale: RefCell<Rc<Value<bool>>>,
    }
    impl Edit {
        fn value(&self) -> f64 {
            let v = (self.get)();
            if v != self.seen.replace(v) {
                self.value.set(v);
            }
            self.value.get()
        }
        fn act(&self) {
            if !(self.set)(self.value.get()) {
                self.value.set((self.get)());
                self.stale.borrow().set(true);
            }
            self.seen.set((self.get)());
        }
    }
    let first = get();
    let e = Rc::new(Edit {
        get: Box::new(get),
        set: Box::new(set),
        value: Value::new(first),
        seen: Value::new(first),
        stale: RefCell::default(),
    });
    let (places, min, max) = (n.places, n.min, n.max);

    let mut list = HList::default();
    let (shown, typed) = (e.clone(), e.clone());
    let mut tb = text_box(
        move || match places {
            Some(p) => crate::utils::fixed(shown.value(), p),
            None => format!("{}", shown.value() as i64),
        },
        |_, _| {},
    )
    .on_unfocus(move |_, text| {
        let last = typed.value();
        let mut v = match text {
            "" | "-" | "." | "-." => 0.0,
            _ => text.parse().unwrap_or(last),
        };
        if places.is_some() && !(min..=max).contains(&v) {
            v = v.clamp(min, max);
            typed.stale.borrow().set(true);
        }
        typed.value.set(v);
        if v != last {
            typed.act();
        }
    });
    e.stale.replace(tb.stale.clone());
    tb.filter = if places.is_some() { decimal_filter } else { int_filter };
    tb.base.min_width = 75.0;
    list.add(tb);

    if n.no_slider || (n.slider_min == 0.0 && n.slider_max == 0.0) {
        for (name, by) in [("+", 1.0), ("-", -1.0)] {
            let e = e.clone();
            list.add(controls::button(name, move |_, _| {
                let v = e.value() + by;
                if (min..=max).contains(&v) {
                    e.value.set(v);
                    e.act();
                }
            }));
        }
    } else {
        let (shown, slid, released) = (e.clone(), e.clone(), e);
        let on_release = n.on_release;
        let whole = places.is_none();
        let mut sl = controls::slider(
            n.slider_min,
            n.slider_max,
            if whole { 1.0 } else { 0.05 },
            move || shown.value(),
            move |_, v| {
                let v = if whole { (v + 0.5).floor() } else { v };
                if v != slid.value.replace(v) && !on_release {
                    slid.act();
                }
            },
            move |_| {
                if on_release {
                    released.act();
                }
            },
        );
        sl.base.min_width = 200.0;
        list.add(sl).center_y().expand_x();
    }
    list
}

/// `WBlockPosEdit`
pub fn block_pos_edit(get: impl Fn() -> [i32; 3] + 'static, set: impl Fn([i32; 3]) + 'static) -> HList {
    let (get, set): (Rc<dyn Fn() -> [i32; 3]>, Rc<dyn Fn([i32; 3])>) = (Rc::new(get), Rc::new(set));
    let mut list = HList::default();
    for i in 0..3 {
        let (g, g2, st) = (get.clone(), get.clone(), set.clone());
        let mut tb = text_box(move || g()[i].to_string(), |_, _| {}).on_unfocus(move |_, text| {
            let mut p = g2();
            if text.is_empty() {
                p = [0; 3];
            } else if let Ok(v) = text.parse() {
                p[i] = v;
            }
            st(p);
        });
        tb.filter = coordinate_filter;
        tb.base.min_width = 75.0;
        list.add(tb);
    }
    if crate::gui::in_world() {
        let st = set.clone();
        list.add(controls::button("Click", move |cx, _| {
            let st = st.clone();
            cx.later(move |host| super::pick_block(host, st));
        }))
        .expand_x();
        list.add(controls::confirmed_button("Set Here", "Confirm", move |cx| {
            let me = cx.host.local_player().and_then(|p| p.entity().position(cx.host));
            if let Some(p) = me {
                set(p.map(|v| v.floor() as i32));
            }
        }))
        .expand_x();
    }
    list
}
