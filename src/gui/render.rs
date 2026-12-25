//! `gui.renderer.GuiRenderer`: everything is drawn in window pixels, through a pose scaled by
//! 1 / GUI scale, in `gui_paint` batches that are split where the scissor changes.
use super::font::{self, Font, Writer};
use super::theme::{Col, Theme};
use mod_api::client::hud_layout::{GuiDraw, GuiVertex, PoseOp};
use mod_api::{DrawContext, Identifier, Text};

enum Item {
    Draw(GuiDraw),
    Clip([f64; 4]),
    Unclip,
    Icon(String, [f64; 2], f64),
    Stack(Box<mod_api::ItemStack>, [f64; 2]),
    Tooltip(Text, [f64; 2]),
    StackTooltip(Box<mod_api::ItemStack>, [f64; 2]),
    /// A stack with its decorations, `size` window pixels square.
    SizedStack(Box<mod_api::ItemStack>, [f64; 2], f64),
    Line(font::Line),
    /// `HudRenderer.entity`: the box in window pixels, yaw and pitch.
    Entity(mod_api::EntityRef, [i32; 4], [f32; 2]),
    /// All of a dynamic texture, its size and its place.
    Sprite(String, [f32; 2], [f64; 4]),
    /// `blurBeforeThisStratum`
    Blur,
}

pub struct Renderer {
    items: Vec<Item>,
    /// Drawn after everything else: open dropdowns.
    post: Vec<Box<dyn FnOnce(&mut Renderer)>>,
    pub alpha: f64,
    clips: Vec<[f64; 4]>,
    pub tooltip: Option<String>,
    /// The pushed poses, for what is drawn outside `gui_paint`.
    poses: Vec<([f64; 2], f64)>,
}

fn argb(c: Col, alpha: f64) -> u32 {
    c.with_alpha((c.a as f64 * alpha).round() as i32).argb()
}

fn texture_id(name: &str) -> Identifier {
    // another mod's icon comes with its namespace
    let (space, name) = name.split_once(':').unwrap_or(("meteor_client", name));
    Identifier::parse(&format!("{space}:textures/icons/gui/{name}.png")).expect("texture id")
}

const QUARTER: f64 = std::f64::consts::FRAC_PI_2;

impl Renderer {
    pub fn new() -> Self {
        Renderer { items: Vec::new(), post: Vec::new(), alpha: 1.0, clips: Vec::new(), tooltip: None, poses: Vec::new() }
    }

    /// Everything `other` has, over what is here.
    pub fn append(&mut self, other: Renderer) {
        self.items.extend(other.items);
    }

    /// Blurs what is drawn so far, the world included, by the player's menu blur.
    pub fn blur(&mut self) {
        self.items.push(Item::Blur);
    }

    pub fn overlay(&mut self, f: impl FnOnce(&mut Renderer) + 'static) {
        self.post.push(Box::new(f));
    }

    pub fn quad(&mut self, x: f64, y: f64, w: f64, h: f64, c: Col) {
        if w <= 0.0 || h <= 0.0 || c.a == 0 {
            return;
        }
        // the pixels whose centre is inside
        let edge = |v: f64| (v - 0.5).ceil() as i32;
        self.items.push(Item::Draw(GuiDraw::Fill {
            x0: edge(x),
            y0: edge(y),
            x1: edge(x + w),
            y1: edge(y + h),
            color: argb(c, self.alpha),
        }));
    }

    /// A plain triangle (`Renderer2D`), in either winding.
    pub fn triangle(&mut self, mut p: [[f64; 2]; 3], c: Col) {
        let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
        // the GUI culls the other winding: the same one `quad4` uses
        if area > 0.0 {
            p.swap(1, 2);
        }
        let v = p.map(|q| GuiVertex { pos: [q[0] as f32, q[1] as f32], argb: argb(c, self.alpha) });
        self.items.push(Item::Draw(GuiDraw::Triangles(vec![v])));
    }

    /// `RoundedRenderer2D.circlePart`: a slice of a circle from `start`, clockwise from the top.
    fn circle_part(&mut self, x: f64, y: f64, radius: f64, start: f64, c: Col) {
        let parts = (radius as i32).max(1);
        let at = |i: i32| {
            let a = start + QUARTER / parts as f64 * i as f64;
            [x + a.sin() * radius, y - a.cos() * radius]
        };
        for i in 0..parts {
            self.triangle([at(i), [x, y], at(i + 1)], c);
        }
    }
    fn circle_part_outline(&mut self, x: f64, y: f64, radius: f64, start: f64, c: Col, s: f64) {
        if s >= radius {
            return self.circle_part(x, y, radius, start, c);
        }
        let parts = (radius as i32).max(1);
        let at = |i: i32, r: f64| {
            let a = start + QUARTER / parts as f64 * i as f64;
            [x + a.sin() * r, y - a.cos() * r]
        };
        for i in 0..parts {
            let (inner, before) = (at(i + 1, radius - s), at(i, radius - s));
            self.triangle([inner, before, at(i, radius)], c);
            self.triangle([inner, at(i, radius), at(i + 1, radius)], c);
        }
    }
    /// `GuiUtils.quadRounded`; a radius of 0 is `quad`.
    pub fn rounded(&mut self, x: f64, y: f64, w: f64, h: f64, c: Col, radius: f64, top: bool) {
        let r = radius.min(h / 2.0).min(w / 2.0);
        if r <= 0.0 {
            return self.quad(x, y, w, h, c);
        }
        if top {
            self.circle_part(x + r, y + r, r, QUARTER * 3.0, c);
            self.quad(x + r, y, w - 2.0 * r, r, c);
            self.circle_part(x + w - r, y + r, r, 0.0, c);
            self.quad(x, y + r, w, h - 2.0 * r, c);
        } else {
            self.quad(x, y, w, h - r, c);
        }
        self.circle_part(x + w - r, y + h - r, r, QUARTER, c);
        self.quad(x + r, y + h - r, w - 2.0 * r, r, c);
        self.circle_part(x + r, y + h - r, r, QUARTER * 2.0, c);
    }
    /// `GuiUtils.quadOutlineRounded`
    pub fn rounded_outline(&mut self, x: f64, y: f64, w: f64, h: f64, c: Col, radius: f64, s: f64) {
        let r = radius.min(h / 2.0).min(w / 2.0);
        if r <= 0.0 {
            self.quad(x, y, w, s, c);
            self.quad(x, y + h - s, w, s, c);
            self.quad(x, y + s, s, h - s * 2.0, c);
            return self.quad(x + w - s, y + s, s, h - s * 2.0, c);
        }
        self.circle_part_outline(x + r, y + r, r, QUARTER * 3.0, c, s);
        self.quad(x + r, y, w - r * 2.0, s, c);
        self.circle_part_outline(x + w - r, y + r, r, 0.0, c, s);
        self.quad(x, y + r, s, h - r * 2.0, c);
        self.quad(x + w - s, y + r, s, h - r * 2.0, c);
        self.circle_part_outline(x + w - r, y + h - r, r, QUARTER, c, s);
        self.quad(x + r, y + h - s, w - r * 2.0, s, c);
        self.circle_part_outline(x + r, y + h - r, r, QUARTER * 2.0, c, s);
    }
    /// `GuiUtils.quadRoundedSide`: only the left or the right corners.
    pub fn rounded_side(&mut self, x: f64, y: f64, w: f64, h: f64, c: Col, radius: f64, right: bool) {
        let r = radius.min(h / 2.0).min(w / 2.0);
        if r <= 0.0 {
            return self.quad(x, y, w, h, c);
        }
        let (cx, first, second) = if right { (x + w - r, 0.0, QUARTER) } else { (x + r, QUARTER * 3.0, QUARTER * 2.0) };
        self.circle_part(cx, y + r, r, first, c);
        self.circle_part(cx, y + h - r, r, second, c);
        self.quad(if right { x } else { x + r }, y, w - r, h, c);
        self.quad(if right { x + w - r } else { x }, y + r, r, h - r * 2.0, c);
    }

    /// `Renderer2D.line`: one pixel wide.
    pub fn line_segment(&mut self, a: [f64; 2], b: [f64; 2], c: Col) {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy);
        if len == 0.0 || c.a == 0 {
            return;
        }
        let (nx, ny) = (-dy / len / 2.0, dx / len / 2.0);
        let p = [[a[0] + nx, a[1] + ny], [b[0] + nx, b[1] + ny], [b[0] - nx, b[1] - ny], [a[0] - nx, a[1] - ny]];
        self.triangle([p[0], p[1], p[2]], c);
        self.triangle([p[0], p[2], p[3]], c);
    }

    /// `itemDecorations`' count, on an icon drawn `k` times as large at `(x, y)`.
    pub fn count(&mut self, label: &str, x: f64, y: f64, k: f64) {
        let at = [x + (17.0 - super::vanilla_width(label)) * k, y + 9.0 * k];
        self.push(vec![PoseOp::Translate(at[0] as f32, at[1] as f32), PoseOp::Scale(k as f32, k as f32)]);
        self.line(Text::literal(label), u32::MAX, true);
        self.pop();
    }

    /// A whole dynamic texture of `size` pixels in `dst` (x, y, width, height).
    pub fn sprite(&mut self, id: &str, size: [f32; 2], dst: [f64; 4]) {
        self.items.push(Item::Sprite(id.to_owned(), size, dst));
    }

    /// `HudRenderer.entity`: a living entity in a box, turned by `[yaw, pitch]`.
    pub fn entity(&mut self, e: mod_api::EntityRef, rect: [i32; 4], look: [f32; 2]) {
        self.items.push(Item::Entity(e, rect, look));
    }

    /// A quad with its own colour per corner: top-left, top-right, bottom-right, bottom-left.
    pub fn quad4(&mut self, x: f64, y: f64, w: f64, h: f64, c: [Col; 4]) {
        let v = |px: f64, py: f64, col: Col| GuiVertex { pos: [px as f32, py as f32], argb: argb(col, self.alpha) };
        let p = [v(x, y, c[0]), v(x + w, y, c[1]), v(x + w, y + h, c[2]), v(x, y + h, c[3])];
        self.items.push(Item::Draw(GuiDraw::Triangles(vec![[p[0], p[3], p[2]], [p[0], p[2], p[1]]])));
    }

    /// The `GuiRenderer` icons (`circle`, `triangle`, `reset`, ...), tinted.
    pub fn texture(&mut self, name: &str, x: f64, y: f64, w: f64, h: f64, c: Col) {
        self.items.push(Item::Draw(GuiDraw::Texture {
            id: texture_id(name),
            x: x.round() as i32,
            y: y.round() as i32,
            w: w.round() as i32,
            h: h.round() as i32,
            uv: [0.0, 0.0],
            src: [64, 64],
            tex: [64, 64],
            color: argb(c, self.alpha),
        }));
    }

    pub fn rotated(&mut self, name: &str, x: f64, y: f64, w: f64, h: f64, degrees: f64, c: Col) {
        if degrees == 0.0 {
            return self.texture(name, x, y, w, h, c);
        }
        let ops = vec![PoseOp::Translate((x + w / 2.0) as f32, (y + h / 2.0) as f32), PoseOp::Rotate(degrees.to_radians() as f32)];
        self.items.push(Item::Draw(GuiDraw::Push(ops)));
        self.texture(name, -w / 2.0, -h / 2.0, w, h, c);
        self.items.push(Item::Draw(GuiDraw::Pop));
    }

    /// `GuiRenderer.text`.
    pub fn text(&mut self, theme: &Theme, text: &str, x: f64, y: f64, c: Col, title: bool) {
        Writer::begin(theme.s(if title { 1.25 } else { 1.0 })).render(self, text, x, y, c, false);
    }

    /// `Font.render`: returns the x after the text.
    pub fn glyphs(&mut self, font: &Font, text: &str, x: f64, y: f64, c: Col, scale: f64) -> f64 {
        let (at, by) = self.poses.last().copied().unwrap_or(([0.0; 2], 1.0));
        let (glyphs, end) = font.place(text, [at[0] + x * by, at[1] + y * by], scale * by);
        let argb = argb(c, self.alpha);
        if argb >> 24 != 0 && !glyphs.is_empty() {
            let moving = !self.poses.is_empty();
            self.items.push(Item::Line(font::Line { font: font.clone(), scale: scale * by, glyphs, argb, moving }));
        }
        (end - at[0]) / by
    }

    /// `graphics.text` at the current pose.
    pub fn vanilla_line(&mut self, text: Text, x: i32, y: i32, c: Col, shadow: bool) {
        let color = c.with_alpha((c.a as f64 / 255.0 * self.alpha * 255.0) as i32).argb();
        self.items.push(Item::Draw(GuiDraw::Text { text, x, y, color, shadow }));
    }

    pub fn head(&mut self, uuid: u128, x: f64, y: f64, size: f64) {
        self.items.push(Item::Draw(GuiDraw::PlayerFace {
            uuid,
            x: x.round() as i32,
            y: y.round() as i32,
            size: size.round() as i32,
            hat: true,
            flip: false,
            color: argb(Col::new(255, 255, 255), self.alpha),
        }));
    }

    /// `WItem`: an item icon `size` pixels square.
    pub fn item(&mut self, id: &str, x: f64, y: f64, size: f64) {
        self.items.push(Item::Icon(id.to_owned(), [x, y], size));
    }

    /// A vanilla item stack with its count and bars, 16 GUI pixels square.
    pub fn stack(&mut self, stack: &mod_api::ItemStack, x: f64, y: f64) {
        self.items.push(Item::Stack(Box::new(stack.clone()), [x, y]));
    }

    /// `graphics.blit` of a whole texture: `src` texels of a `tex` sized image, tinted.
    #[allow(clippy::too_many_arguments)]
    pub fn image(&mut self, id: &str, x: f64, y: f64, w: f64, h: f64, src: [i32; 2], tex: [i32; 2], color: u32) {
        let Ok(id) = Identifier::parse(id) else { return };
        let r = |v: f64| v.round() as i32;
        self.items.push(Item::Draw(GuiDraw::Texture { id, x: r(x), y: r(y), w: r(w), h: r(h), uv: [0.0, 0.0], src, tex, color }));
    }
    /// The part of a picture from `uv` on, `src` big, over `[x, y, w, h]`.
    pub fn image_part(&mut self, id: &str, rect: [f64; 4], uv: [f32; 2], src: [i32; 2], tex: [i32; 2], color: u32) {
        let Ok(id) = Identifier::parse(id) else { return };
        let [x, y, w, h] = rect;
        let r = |v: f64| v.round() as i32;
        let (x, y, w, h) = (r(x), r(y), r(x + w) - r(x), r(y + h) - r(y));
        self.items.push(Item::Draw(GuiDraw::Texture { id, x, y, w, h, uv, src, tex, color }));
    }

    /// Vanilla font text at GUI scale `gs`, no shadow.
    pub fn vanilla_text(&mut self, text: Text, x: f64, y: f64, gs: f64, color: u32) {
        let ops = vec![PoseOp::Translate(x as f32, y as f32), PoseOp::Scale(gs as f32, gs as f32)];
        self.items.push(Item::Draw(GuiDraw::Push(ops)));
        self.items.push(Item::Draw(GuiDraw::Text { text, x: 0, y: 0, color, shadow: false }));
        self.items.push(Item::Draw(GuiDraw::Pop));
    }

    /// `GuiGraphics.item` + `itemDecorations` (without the count) at any size.
    pub fn sized_stack(&mut self, stack: &mod_api::ItemStack, x: f64, y: f64, size: f64) {
        self.items.push(Item::SizedStack(Box::new(stack.clone()), [x, y], size));
    }

    /// `pose.pushMatrix` with these operations; every `push` needs its `pop` before an item.
    pub fn push(&mut self, ops: Vec<PoseOp>) {
        let (mut at, mut by) = self.poses.last().copied().unwrap_or(([0.0; 2], 1.0));
        for op in &ops {
            match *op {
                PoseOp::Translate(x, y) => at = [at[0] + x as f64 * by, at[1] + y as f64 * by],
                PoseOp::Scale(x, _) => by *= x as f64,
                // no text is drawn turned
                PoseOp::Rotate(_) => {}
            }
        }
        self.poses.push((at, by));
        self.items.push(Item::Draw(GuiDraw::Push(ops)));
    }

    pub fn pop(&mut self) {
        self.poses.pop();
        self.items.push(Item::Draw(GuiDraw::Pop));
    }

    /// One already styled line at the current pose's origin.
    pub fn line(&mut self, text: Text, color: u32, shadow: bool) {
        self.items.push(Item::Draw(GuiDraw::Text { text, x: 0, y: 0, color, shadow }));
    }

    /// A vanilla tooltip at a point.
    pub fn vanilla_tooltip(&mut self, line: Text, x: f64, y: f64) {
        self.items.push(Item::Tooltip(line, [x, y]));
    }

    /// The whole tooltip of a stack, beside this point.
    pub fn stack_tooltip(&mut self, stack: &mod_api::ItemStack, x: f64, y: f64) {
        self.items.push(Item::StackTooltip(Box::new(stack.clone()), [x, y]));
    }

    /// `blitSprite` of the GUI atlas.
    pub fn gui_sprite(&mut self, id: &str, x: f64, y: f64, w: f64, h: f64) {
        let r = |v: f64| v.round() as i32;
        self.items.push(Item::Draw(GuiDraw::Sprite {
            sprite: id.to_owned().into(),
            x: r(x),
            y: r(y),
            w: r(w),
            h: r(h),
            region: None,
            color: u32::MAX,
            blend: mod_api::client::hud_layout::Blend::Textured,
        }));
    }

    pub fn scissor_start(&mut self, x: f64, y: f64, w: f64, h: f64) {
        let mut r = [x, y, x + w, y + h];
        if let Some(p) = self.clips.last() {
            r = [r[0].max(p[0]), r[1].max(p[1]), r[2].min(p[2]), r[3].min(p[3])];
        }
        r = [r[0], r[1], r[2].max(r[0]), r[3].max(r[1])];
        self.clips.push(r);
        self.items.push(Item::Clip(r));
    }

    pub fn scissor_end(&mut self) {
        self.clips.pop();
        self.items.push(Item::Unclip);
    }

    pub fn finish(mut self, draw: &mut dyn DrawContext, host: &dyn mod_api::ClientHost, gs: f64) {
        for f in std::mem::take(&mut self.post) {
            f(&mut self);
        }
        let inv = (1.0 / gs) as f32;
        let mut batch: Vec<GuiDraw> = Vec::new();
        // the poses pushed in `batch`, put back after something is drawn outside it
        let mut open: Vec<GuiDraw> = Vec::new();
        let flush = |batch: &mut Vec<GuiDraw>, draw: &mut dyn DrawContext| {
            if batch.is_empty() {
                return;
            }
            let mut all = vec![GuiDraw::Push(vec![PoseOp::Scale(inv, inv)])];
            all.append(batch);
            all.push(GuiDraw::Pop);
            if let Err(e) = draw.gui_paint_checked(&all) {
                eprintln!("[meteor-client] GUI paint refused: {e:?}");
            }
        };
        for item in self.items {
            match item {
                Item::Draw(d) => {
                    match &d {
                        GuiDraw::Push(_) => open.push(d.clone()),
                        GuiDraw::Pop => drop(open.pop()),
                        _ => {}
                    }
                    batch.push(d);
                }
                Item::Line(line) => {
                    batch.extend(open.iter().map(|_| GuiDraw::Pop));
                    flush(&mut batch, draw);
                    font::draw(draw, &line, gs);
                    batch.extend(open.iter().cloned());
                }
                Item::Clip(r) => {
                    flush(&mut batch, draw);
                    let g = |v: f64| (v / gs) as f32;
                    // nested clips are already intersected
                    let _ = draw.push_clip([g(r[0]), g(r[1]), g(r[2] - r[0]), g(r[3] - r[1])]);
                }
                Item::Unclip => {
                    flush(&mut batch, draw);
                    let _ = draw.pop_clip();
                }
                Item::Blur => {
                    flush(&mut batch, draw);
                    draw.blur_behind();
                }
                Item::Stack(stack, [x, y]) => {
                    flush(&mut batch, draw);
                    draw.gui_draw_item_with(&stack, [(x / gs) as f32, (y / gs) as f32], None);
                }
                Item::SizedStack(stack, [x, y], size) => {
                    flush(&mut batch, draw);
                    draw.item_stack(&stack, [(x / gs) as f32, (y / gs) as f32], (size / gs) as f32);
                }
                Item::Entity(e, [x, y, w, h], look) => {
                    flush(&mut batch, draw);
                    let s = 1.0 / gs as f32;
                    let to = |v: i32| (v as f32 * s) as i32 as f32;
                    let rect = [to(x), to(y), to(x + w), to(y + h)];
                    let centre = [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
                    let tall = e.dimensions(host).map_or(1.8, |d| d[1] as f32);
                    let view = mod_api::GuiEntityView::new(
                        rect,
                        w.max(h) as f32 * s / 2.0,
                        // the feet go one block below the centre whatever the height
                        1.0 - tall / 2.0,
                        mod_api::GuiEntityLook::At([centre[0] - look[0], centre[1] - look[1]]),
                    );
                    crate::hud::upright(|| {
                        let _ = draw.entity(&mod_api::GuiEntity::Existing(e), view);
                    });
                }
                Item::Sprite(id, [w, h], dst) => {
                    flush(&mut batch, draw);
                    draw.sprite(&id, [0.0, 0.0, w, h], dst.map(|v| (v / gs) as f32), None);
                }
                Item::Tooltip(line, [x, y]) => {
                    flush(&mut batch, draw);
                    if let Err(e) = draw.gui_tooltip(&[line], [(x / gs) as f32, (y / gs) as f32]) {
                        eprintln!("[meteor-client] tooltip refused: {e:?}");
                    }
                }
                Item::StackTooltip(stack, [x, y]) => {
                    flush(&mut batch, draw);
                    let at = [(x / gs) as f32, (y / gs) as f32];
                    crate::modules::render::better_tooltips::draw_stack_tooltip(draw, host, &stack, at);
                }
                Item::Icon(id, [x, y], size) => {
                    flush(&mut batch, draw);
                    if let Some(key) = Identifier::parse(&id).ok().and_then(|i| host.item_key(&i)) {
                        draw.item(key, [(x / gs) as f32, (y / gs) as f32], (size / gs) as f32);
                    }
                }
            }
        }
        flush(&mut batch, draw);
    }
}
