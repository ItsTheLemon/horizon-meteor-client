//! `systems.hud.HudRenderer`: window pixels, any text scale, and Java's order on screen. Meteor's
//! own meshes go to the screen at once (textures, then lines, quads and custom text); what goes
//! through the game's GUI (items, vanilla text, entities, maps) is drawn over all of them.
use crate::gui::font::{self, Font, Writer};
use crate::gui::render::Renderer;
use crate::renderer::{Color, rgba};
use crate::systems::hud;
use mod_api::{ClientHost, DrawContext, EntityRef, ItemStack};

/// `Color.GRAY`.
pub const GRAY: Color = Color::new(128, 128, 128);
pub const WHITE: Color = Color::new(255, 255, 255);

#[derive(Clone, Copy)]
enum Shape {
    Line([f64; 4], Color),
    Quad([f64; 4], [Color; 4]),
}

pub struct HudRenderer<'a> {
    pub host: &'a dyn ClientHost,
    /// `event.frameTime`: seconds since the last frame.
    pub delta: f64,
    /// `mc.getDeltaTracker().getGameTimeDeltaTicks()`.
    pub ticks: f64,
    pub partial: f32,
    custom: bool,
    text_scale: f64,
    /// `Renderer2D.COLOR`: what was added since `begin`; it stays after `render`.
    mesh: Vec<Shape>,
    textures: Renderer,
    /// Everything `Renderer2D.COLOR.render()` and the custom fonts have put on screen.
    drawn: Renderer,
    text: Renderer,
    queue: Renderer,
    posts: Vec<Post>,
}

/// A task that waits for the HUD's own shapes and text to be drawn.
pub type Post = Box<dyn FnOnce(&mut HudRenderer)>;

impl<'a> HudRenderer<'a> {
    pub fn new(host: &'a dyn ClientHost, ticks: f64) -> Self {
        let hud = hud::get();
        HudRenderer {
            host,
            delta: ticks / 20.0,
            ticks,
            partial: host.camera().map_or(1.0, |c| c.partial_tick),
            custom: hud.custom_font.get(),
            text_scale: hud.text_scale.get(),
            mesh: Vec::new(),
            textures: Renderer::new(),
            drawn: Renderer::new(),
            text: Renderer::new(),
            queue: Renderer::new(),
            posts: Vec::new(),
        }
    }

    pub fn post(&mut self, f: impl FnOnce(&mut HudRenderer) + 'static) {
        self.posts.push(Box::new(f));
    }
    pub fn take_posts(&mut self) -> Vec<Post> {
        std::mem::take(&mut self.posts)
    }

    /// `Renderer2D.COLOR.begin()`.
    pub fn color_begin(&mut self) {
        self.mesh.clear();
    }

    /// `Renderer2D.COLOR.render()`, with everything scaled by `scale` about the window's corner.
    pub fn color_render(&mut self, scale: f64) {
        let mut shapes = self.mesh.clone();
        shapes.sort_by_key(|s| matches!(s, Shape::Quad(..)));
        for s in shapes {
            match s {
                Shape::Line(p, c) => {
                    let p = p.map(|v| v * scale);
                    self.drawn.line_segment([p[0], p[1]], [p[2], p[3]], c);
                }
                Shape::Quad(q, c) => {
                    let [x, y, w, h] = q.map(|v| v * scale);
                    if c[1..].iter().all(|o| *o == c[0]) && w >= 0.0 && h >= 0.0 {
                        self.drawn.quad(x, y, w, h, c[0]);
                    } else {
                        self.drawn.quad4(x, y, w, h, c);
                    }
                }
            }
        }
    }

    /// The first half of `end()`: the shapes and the custom text; what follows is a `post` task.
    pub fn flush(&mut self) {
        self.color_render(1.0);
        let text = std::mem::replace(&mut self.text, Renderer::new());
        self.drawn.append(text);
    }

    pub fn finish(self, draw: &mut dyn DrawContext) {
        let mut all = self.textures;
        all.append(self.drawn);
        all.append(self.queue);
        all.finish(draw, self.host, crate::gui::gui_scale(self.host));
    }

    pub fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, c: Color) {
        self.mesh.push(Shape::Line([x1, y1, x2, y2], c));
    }
    pub fn box_lines(&mut self, x: f64, y: f64, w: f64, h: f64, c: Color) {
        self.line(x, y, x, y + h, c);
        self.line(x, y + h, x + w, y + h, c);
        self.line(x + w, y + h, x + w, y, c);
        self.line(x + w, y, x, y, c);
    }
    pub fn quad(&mut self, x: f64, y: f64, w: f64, h: f64, c: Color) {
        self.mesh.push(Shape::Quad([x, y, w, h], [c; 4]));
    }
    /// Top left, top right, bottom right, bottom left.
    pub fn quad4(&mut self, x: f64, y: f64, w: f64, h: f64, c: [Color; 4]) {
        self.mesh.push(Shape::Quad([x, y, w, h], c));
    }
    pub fn texture(&mut self, id: &str, x: f64, y: f64, w: f64, h: f64, c: Color) {
        self.textures.image(id, x, y, w, h, [1, 1], [1, 1], c.argb());
    }
    pub fn texture_part(&mut self, id: &str, rect: [f64; 4], uv: [f32; 2], src: [i32; 2], tex: [i32; 2], c: Color) {
        self.textures.image_part(id, rect, uv, src, tex, c.argb());
    }

    fn font(&self, scale: f64) -> Font {
        font::font((scale / (1.0 / 18.0)).round() as i32)
    }

    /// Returns the x after the text.
    pub fn text(&mut self, text: &str, x: f64, y: f64, c: Color, shadow: bool, scale: f64) -> f64 {
        if !self.custom {
            return Writer::Vanilla(scale * 2.0).render(&mut self.queue, text, x, y, c, shadow);
        }
        let font = self.font(scale);
        if shadow {
            let under = rgba(60, 60, 60, (c.a as f64 / 255.0 * 180.0) as i32);
            self.text.glyphs(&font, text, x + 1.0, y + 1.0, under, scale);
        }
        self.text.glyphs(&font, text, x, y, c, scale)
    }
    pub fn text_width(&self, text: &str, shadow: bool, scale: f64) -> f64 {
        if text.is_empty() {
            return 0.0;
        }
        if !self.custom {
            return Writer::Vanilla(scale * 2.0).width(text, shadow);
        }
        self.font(scale).width(text) * scale + shadow as i32 as f64
    }
    pub fn text_height(&self, shadow: bool, scale: f64) -> f64 {
        if !self.custom {
            return Writer::Vanilla(scale * 2.0).height(shadow);
        }
        (self.font(scale).height as f64 + 1.0 + shadow as i32 as f64) * scale
    }
    /// `Hud.getTextScale()`, which is what a scale of -1 means.
    pub fn default_scale(&self) -> f64 {
        self.text_scale
    }

    /// Text of `TextRenderer.get()` in a `post` task: `scale` as for its `begin`, `by` the pose.
    pub fn write(&mut self, w: &Writer, text: &str, x: f64, y: f64, c: Color, shadow: bool) -> f64 {
        let on = if matches!(w, Writer::Custom { .. }) { &mut self.drawn } else { &mut self.queue };
        w.render(on, text, x, y, c, shadow)
    }
    /// The model view stack scaled by `by` for custom text; the game's own GUI does not see it.
    pub fn scaled_write(&mut self, by: f64, f: impl FnOnce(&mut Self)) {
        self.drawn.push(vec![mod_api::client::hud_layout::PoseOp::Scale(by as f32, by as f32)]);
        f(self);
        self.drawn.pop();
    }

    /// `RenderUtils.drawItem` at 1 / GUI scale. `count` is the text in place of the count.
    pub fn item(&mut self, stack: Option<&ItemStack>, x: i32, y: i32, scale: f32, overlay: bool, count: Option<&str>) {
        let Some(stack) = stack else { return };
        let at = |v: i32| ((v as f32 / scale) as i32) as f64 * scale as f64;
        let (x, y, k) = (at(x), at(y), scale as f64);
        if !overlay {
            // the decorations are the bar and the count
            let mut plain = stack.clone();
            plain.set_damage(0);
            return self.queue.sized_stack(&plain, x, y, 16.0 * k);
        }
        self.queue.sized_stack(stack, x, y, 16.0 * k);
        let label = match count {
            Some(c) => c.to_owned(),
            None if stack.count() != 1 => stack.count().to_string(),
            None => return,
        };
        self.queue.count(&label, x, y, k);
    }

    pub fn entity(&mut self, e: EntityRef, x: i32, y: i32, w: i32, h: i32, yaw: f32, pitch: f32) {
        self.queue.entity(e, [x, y, w, h], [yaw, pitch]);
    }
    /// `PlayerFaceExtractor`: a player's face, turned about its corner.
    pub fn face(&mut self, uuid: u128, x: f64, y: f64, size: f64, degrees: f32) {
        use mod_api::client::hud_layout::PoseOp;
        self.queue.push(vec![PoseOp::Translate(x as f32, y as f32), PoseOp::Rotate(degrees.to_radians())]);
        self.queue.head(uuid, 0.0, 0.0, size);
        self.queue.pop();
    }
    /// A map as the game's GUI draws one.
    pub fn map(&mut self, id: i32, x: f64, y: f64, scale: f64) {
        super::map::draw(&mut self.queue, id, x, y, scale);
    }
}
