//! `renderer.Fonts`, `renderer.text.Font`, `CustomTextRenderer` and `utils.render.FontUtils`:
//! Meteor draws its custom font itself, from a glyph atlas it makes at five sizes (the HUD at any
//! size), two samples per pixel each way and with a linear filter. Horizon's mod textures are
//! drawn without a filter, so the filtering is done here: each glyph is kept as it looks on
//! screen at its scale and its place within a pixel, and drawn pixel for pixel.
use crate::settings::FontFace;
use super::render::Renderer;
use super::theme::Col;
use ab_glyph_rasterizer::{Point, Rasterizer, point};
use mod_api::client::hud_layout::PoseOp;
use mod_api::{ClientHost, DrawContext, Identifier, Text};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::rc::Rc;

crate::meteor_enum!(pub enum Type {
    Regular => "Regular",
    Bold => "Bold",
    Italic => "Italic",
    BoldItalic => "Bold Italic",
});

impl Type {
    /// `FontInfo.Type.fromString`.
    pub fn from_name(s: &str) -> Type {
        match s {
            "Bold" => Type::Bold,
            "Italic" => Type::Italic,
            "Bold Italic" | "BoldItalic" => Type::BoldItalic,
            _ => Type::Regular,
        }
    }
}

const BUILTIN: [&[u8]; 2] = [
    include_bytes!("../../assets/meteor_client/fonts/jetbrains_mono.ttf"),
    include_bytes!("../../assets/meteor_client/fonts/comfortaa.ttf"),
];
/// The names a system font may not take (`Fonts.BUILTIN_FONTS`). Java also ships Tw Cen MT and Pixelation,
/// whose licences do not allow it here: they are there when the system has them.
const BUILTIN_NAMES: [&str; 2] = ["JetBrains Mono", "Comfortaa"];
const DEFAULT: usize = 1;

#[derive(Clone)]
enum Source {
    Builtin(&'static [u8]),
    System(PathBuf),
}

/// `FontFamily`.
pub struct Family {
    pub name: String,
    faces: Vec<(Type, Source)>,
}

impl Family {
    pub fn has(&self, kind: Type) -> bool {
        self.faces.iter().any(|f| f.0 == kind)
    }
}

/// The family and type of a TrueType file, read from its `name` table alone.
fn font_info(file: &mut (impl Read + Seek)) -> Option<(String, Type)> {
    let mut head = [0u8; 12];
    file.read_exact(&mut head).ok()?;
    if head[..5] != [0, 1, 0, 0, 0] {
        return None;
    }
    let mut tables = vec![0u8; u16::from_be_bytes([head[4], head[5]]) as usize * 16];
    file.read_exact(&mut tables).ok()?;
    let row = tables.chunks_exact(16).find(|t| &t[..4] == b"name")?;
    let int = |b: &[u8]| u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
    file.seek(SeekFrom::Start(int(&row[8..12]) as u64)).ok()?;
    let mut name = vec![0u8; int(&row[12..16]).min(1 << 20) as usize];
    file.read_exact(&mut name).ok()?;
    let short = |at: usize| name.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize);
    let (count, strings) = (short(2)?, short(4)?);
    // Microsoft platform, Unicode BMP, English
    let text = |id: usize| {
        let r = (0..count).map(|i| 6 + i * 12).find(|&r| {
            [short(r), short(r + 2), short(r + 4), short(r + 6)] == [Some(3), Some(1), Some(0x409), Some(id)]
        })?;
        let at = strings + short(r + 10)?;
        let units: Vec<u16> =
            name.get(at..at + short(r + 8)?)?.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect();
        Some(String::from_utf16_lossy(&units))
    };
    Some((text(1)?, Type::from_name(&text(2)?)))
}

fn add(families: &mut Vec<Family>, (name, kind): (String, Type), source: Source) {
    let i = families.iter().position(|f| f.name.eq_ignore_ascii_case(&name)).unwrap_or_else(|| {
        families.push(Family { name, faces: Vec::new() });
        families.len() - 1
    });
    if !families[i].has(kind) {
        families[i].faces.push((kind, source));
    }
}

fn load_system(families: &mut Vec<Family>, dir: &Path) {
    let Ok(files) = std::fs::read_dir(dir) else { return };
    for path in files.flatten().map(|f| f.path()) {
        if path.is_dir() {
            load_system(families, &path);
        } else if path.to_string_lossy().ends_with(".ttf") {
            let info = std::fs::File::open(&path).ok().and_then(|f| font_info(&mut std::io::BufReader::new(f)));
            if let Some(info) = info.filter(|i| !BUILTIN_NAMES.contains(&i.0.as_str())) {
                add(families, info, Source::System(path));
            }
        }
    }
}

fn search_paths() -> Vec<PathBuf> {
    let home = PathBuf::from(std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default());
    if cfg!(windows) {
        let root = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()));
        vec![home.join("AppData\\Local\\Microsoft\\Windows\\Fonts"), root.join("Fonts")]
    } else if cfg!(target_os = "macos") {
        vec![home.join("Library/Fonts"), PathBuf::from("/System/Library/Fonts")]
    } else {
        vec![home.join(".local/share/fonts"), home.join(".fonts"), PathBuf::from("/usr/share/fonts")]
    }
}

/// A font file in memory.
pub struct Face {
    id: u32,
    data: &'static [u8],
    ascent: f64,
    /// `ascent - descent`, which stb calls the font's height.
    line: f64,
    advances: RefCell<HashMap<char, f64>>,
}

/// `Font`'s packed ranges; other characters show as spaces.
fn shown(c: char) -> char {
    match c as u32 {
        32..=126 | 160..=255 | 256..=383 | 880..=1023 | 1024..=1279 | 8734 => c,
        _ => ' ',
    }
}

impl Face {
    fn new(data: &'static [u8]) -> Option<Face> {
        thread_local! {
            static NEXT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
        }
        let f = ttf_parser::Face::parse(data, 0).ok()?;
        let hhea = f.tables().hhea;
        let id = NEXT.get();
        NEXT.set(id + 1);
        let (up, down) = (hhea.ascender as f64, hhea.descender as f64);
        Some(Face { id, data, ascent: up, line: up - down, advances: RefCell::default() })
    }
    /// In font units.
    fn advance(&self, c: char) -> f64 {
        *self.advances.borrow_mut().entry(shown(c)).or_insert_with_key(|c| {
            let Ok(f) = ttf_parser::Face::parse(self.data, 0) else { return 0.0 };
            let glyph = f.glyph_index(*c).unwrap_or(ttf_parser::GlyphId(0));
            f.glyph_hor_advance(glyph).unwrap_or(0) as f64
        })
    }
}

/// `renderer.text.Font`: a face at a height in pixels.
#[derive(Clone)]
pub struct Font {
    face: Rc<Face>,
    pub height: i32,
}

impl Font {
    fn unit(&self) -> f64 {
        self.height as f64 / self.face.line
    }
    /// `getWidth`: without any scale.
    pub fn width(&self, text: &str) -> f64 {
        text.chars().map(|c| self.face.advance(c)).sum::<f64>() * self.unit()
    }
    /// The glyphs of a line whose top left is `at`, and the x after it.
    pub fn place(&self, text: &str, at: [f64; 2], scale: f64) -> (Vec<(char, [f64; 2])>, f64) {
        let y = at[1] + self.face.ascent * self.unit() * scale;
        let mut x = at[0];
        let glyphs = text
            .chars()
            .map(|c| {
                let here = (shown(c), [x, y]);
                x += self.face.advance(c) * self.unit() * scale;
                here
            })
            .filter(|g| !g.0.is_whitespace())
            .collect();
        (glyphs, x)
    }
    /// stb's packed bitmap of one glyph: twice the size, box filtered.
    fn bitmap(&self, c: char) -> Option<Bitmap> {
        const OVER: f32 = 2.0;
        let f = ttf_parser::Face::parse(self.face.data, 0).ok()?;
        let glyph = f.glyph_index(c).unwrap_or(ttf_parser::GlyphId(0));
        let k = self.unit() as f32 * OVER;
        let b = f.glyph_bounding_box(glyph)?;
        let (x0, x1) = ((b.x_min as f32 * k).floor(), (b.x_max as f32 * k).ceil());
        let (y0, y1) = ((-b.y_max as f32 * k).floor(), (-b.y_min as f32 * k).ceil());
        let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
        if w == 0 || h == 0 {
            return None;
        }
        let mut pen = Pen { raster: Rasterizer::new(w, h), k, x0, y0, start: point(0.0, 0.0), last: point(0.0, 0.0) };
        f.outline_glyph(glyph, &mut pen)?;
        let mut sharp = vec![0.0f32; w * h];
        pen.raster.for_each_pixel(|i, a| sharp[i] = a.min(1.0));
        // the prefilter averages each sample with the one before it, across and then down
        let at = |x: isize, y: isize| {
            if x < 0 || y < 0 || x >= w as isize || y >= h as isize { 0.0 } else { sharp[y as usize * w + x as usize] }
        };
        let (fw, fh) = (w + 1, h + 1);
        let texels = (0..fw * fh)
            .map(|i| {
                let (x, y) = ((i % fw) as isize, (i / fw) as isize);
                (at(x, y) + at(x - 1, y) + at(x, y - 1) + at(x - 1, y - 1)) / 4.0
            })
            .collect();
        let shift = -(OVER - 1.0) / (2.0 * OVER);
        Some(Bitmap { size: [fw, fh], origin: [x0 / OVER + shift, y0 / OVER + shift], texels })
    }
}

/// Texels at half a pixel each, from `origin` pixels off the pen.
struct Bitmap {
    size: [usize; 2],
    origin: [f32; 2],
    texels: Vec<f32>,
}

impl Bitmap {
    /// What the linear filter shows on screen: the first pixel (from the pen's), size and alpha.
    fn sampled(&self, scale: f32, phase: [f32; 2]) -> ([i32; 2], [usize; 2], Vec<u8>) {
        let edge = |i: usize| {
            let from = phase[i] + self.origin[i] * scale;
            let to = from + self.size[i] as f32 / 2.0 * scale;
            // pixels whose centre is inside the quad
            let first = (from - 0.5).ceil() as i32;
            (first, ((to - 0.5).ceil() as i32 - first).max(0) as usize)
        };
        let ((left, w), (top, h)) = (edge(0), edge(1));
        let texel = |x: i32, y: i32| {
            let (x, y) = (x.clamp(0, self.size[0] as i32 - 1), y.clamp(0, self.size[1] as i32 - 1));
            self.texels[y as usize * self.size[0] + x as usize]
        };
        let mut out = Vec::with_capacity(w * h);
        for j in 0..h as i32 {
            for i in 0..w as i32 {
                let at = |p: i32, axis: usize| ((p as f32 + 0.5 - phase[axis]) / scale - self.origin[axis]) * 2.0 - 0.5;
                let (u, v) = (at(left + i, 0), at(top + j, 1));
                let (x, y) = (u.floor(), v.floor());
                let (fx, fy) = (u - x, v - y);
                let (x, y) = (x as i32, y as i32);
                let a = (texel(x, y) * (1.0 - fx) + texel(x + 1, y) * fx) * (1.0 - fy)
                    + (texel(x, y + 1) * (1.0 - fx) + texel(x + 1, y + 1) * fx) * fy;
                out.push((a * 255.0 + 0.5) as u8);
            }
        }
        ([left, top], [w, h], out)
    }
}

struct Pen {
    raster: Rasterizer,
    k: f32,
    x0: f32,
    y0: f32,
    start: Point,
    last: Point,
}

impl Pen {
    fn at(&self, x: f32, y: f32) -> Point {
        point(x * self.k - self.x0, -y * self.k - self.y0)
    }
}

impl ttf_parser::OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = self.at(x, y);
        self.last = self.start;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let to = self.at(x, y);
        self.raster.draw_line(self.last, to);
        self.last = to;
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (c, to) = (self.at(x1, y1), self.at(x, y));
        self.raster.draw_quad(self.last, c, to);
        self.last = to;
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, to) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.raster.draw_cubic(self.last, a, b, to);
        self.last = to;
    }
    fn close(&mut self) {
        self.raster.draw_line(self.last, self.start);
        self.last = self.start;
    }
}

const PAGE: u32 = 1024;
const PAGES: usize = 4;
/// Places within a pixel a glyph is kept for, in still text and in text that moves.
const STILL: f64 = 8.0;
const MOVING: f64 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    face: u32,
    height: i32,
    /// The scale's bits.
    scale: u32,
    c: char,
    phase: [u8; 2],
}

#[derive(Clone, Copy)]
struct Slot {
    page: usize,
    at: [u32; 2],
    size: [u32; 2],
    /// From the pen's pixel to the picture's top left.
    offset: [i32; 2],
    /// Height times scale, to stand in for another size.
    pixels: f32,
    ready: bool,
}

struct Page {
    rgba: Vec<u8>,
    made: bool,
    /// Rows changed since the last upload.
    dirty: Option<[u32; 2]>,
    shelf: [u32; 3],
}

#[derive(Default)]
struct Atlas {
    pages: Vec<Page>,
    /// The page being filled.
    page: usize,
    bitmaps: HashMap<(u32, i32, char), Option<Rc<Bitmap>>>,
    slots: HashMap<Key, Option<Slot>>,
    /// The last picture of a character, to show while a new one is on its way.
    last: HashMap<(u32, char), Slot>,
}

impl Atlas {
    /// Room for a picture, with a pixel between neighbours.
    fn room(&mut self, [w, h]: [u32; 2]) -> Option<(usize, [u32; 2])> {
        if w >= PAGE || h >= PAGE {
            return None;
        }
        while self.page < PAGES {
            if self.page == self.pages.len() {
                self.pages.push(Page {
                    rgba: [255, 255, 255, 0].repeat((PAGE * PAGE) as usize),
                    made: false,
                    dirty: None,
                    shelf: [0; 3],
                });
            }
            let p = &mut self.pages[self.page];
            let [x, y, tall] = p.shelf;
            if x + w < PAGE && y + h < PAGE {
                p.shelf = [x + w + 1, y, tall.max(h + 1)];
                return Some((self.page, [x, y]));
            }
            if x > 0 && y + tall + h < PAGE {
                p.shelf = [0, y + tall, 0];
            } else {
                self.page += 1;
            }
        }
        None
    }
    fn make(&mut self, font: &Font, key: Key) -> Option<Slot> {
        let scale = f32::from_bits(key.scale);
        let phase = key.phase.map(|p| p as f32 / STILL as f32);
        let (offset, [w, h], alpha) = self
            .bitmaps
            .entry((key.face, key.height, key.c))
            .or_insert_with(|| font.bitmap(key.c).map(Rc::new))
            .as_ref()?
            .sampled(scale, phase);
        if w == 0 || h == 0 {
            return None;
        }
        let size = [w as u32, h as u32];
        let (page, at) = match self.room(size) {
            Some(r) => r,
            None => {
                // everything drawn from now on is made again
                self.slots.clear();
                self.last.clear();
                for p in &mut self.pages {
                    p.shelf = [0; 3];
                    p.rgba.chunks_exact_mut(4).for_each(|t| t[3] = 0);
                    p.dirty = Some([0, PAGE]);
                }
                self.page = 0;
                self.room(size)?
            }
        };
        let p = &mut self.pages[page];
        for (row, line) in alpha.chunks_exact(w).enumerate() {
            let start = ((at[1] as usize + row) * PAGE as usize + at[0] as usize) * 4;
            for (i, a) in line.iter().enumerate() {
                p.rgba[start + i * 4 + 3] = *a;
            }
        }
        let rows = p.dirty.unwrap_or([PAGE, 0]);
        p.dirty = Some([rows[0].min(at[1]), rows[1].max(at[1] + size[1])]);
        Some(Slot { page, at, size, offset, pixels: key.height as f32 * scale, ready: false })
    }
    fn upload(&mut self, host: &mut dyn ClientHost) {
        for (i, p) in self.pages.iter_mut().enumerate() {
            let Some([from, to]) = p.dirty else { continue };
            let Ok(id) = Identifier::parse(PAGE_IDS[i]) else { continue };
            let done = if p.made {
                let bytes = &p.rgba[(from * PAGE * 4) as usize..(to * PAGE * 4) as usize];
                host.update_dynamic_texture_region(&id, [0, from], [PAGE, to - from], bytes)
            } else {
                host.create_dynamic_texture(&id, PAGE, PAGE, &p.rgba)
            };
            match done {
                Ok(()) => (p.made, p.dirty) = (true, None),
                Err(e) => eprintln!("[meteor-client] font texture refused: {e:?}"),
            }
        }
        let clean: Vec<bool> = self.pages.iter().map(|p| p.dirty.is_none()).collect();
        for (key, slot) in &mut self.slots {
            if let Some(s) = slot.as_mut().filter(|s| !s.ready && clean[s.page]) {
                s.ready = true;
                self.last.insert((key.face, key.c), *s);
            }
        }
    }
}

const PAGE_IDS: [&str; PAGES] =
    ["meteor_client:font/0", "meteor_client:font/1", "meteor_client:font/2", "meteor_client:font/3"];

#[derive(Default)]
struct Fonts {
    families: Option<Rc<Vec<Family>>>,
    face: Option<(FontFace, Rc<Face>)>,
    atlas: Atlas,
    uploading: bool,
}

thread_local! {
    static FONTS: RefCell<Fonts> = RefCell::default();
}

/// `Fonts.FONT_FAMILIES`, by name.
pub fn families() -> Rc<Vec<Family>> {
    FONTS.with_borrow_mut(|f| {
        f.families
            .get_or_insert_with(|| {
                let mut all = Vec::new();
                for data in BUILTIN {
                    if let Some(info) = font_info(&mut std::io::Cursor::new(data)) {
                        add(&mut all, info, Source::Builtin(data));
                    }
                }
                for dir in search_paths() {
                    load_system(&mut all, &dir);
                }
                all.sort_by(|a, b| a.name.cmp(&b.name));
                eprintln!("[meteor-client] Found {} font families.", all.len());
                Rc::new(all)
            })
            .clone()
    })
}

fn load(wanted: &FontFace) -> Option<Face> {
    let kind = Type::from_name(&wanted.style);
    if wanted.family == BUILTIN_NAMES[DEFAULT] {
        return Face::new(BUILTIN[DEFAULT]);
    }
    let families = families();
    let family = families.iter().find(|f| f.name.eq_ignore_ascii_case(&wanted.family))?;
    match family.faces.iter().find(|f| f.0 == kind)?.1.clone() {
        Source::Builtin(data) => Face::new(data),
        // kept for the rest of the run, like Java's renderer keeps its atlas
        Source::System(path) => Face::new(Vec::leak(std::fs::read(path).ok()?)),
    }
}

/// `Fonts.RENDERER`'s face: the one in the config, or the default when it can't be loaded.
fn face() -> Rc<Face> {
    let wanted = crate::systems::config::get().font.get();
    if let Some(f) = FONTS.with_borrow(|f| f.face.as_ref().filter(|(w, _)| *w == wanted).map(|f| f.1.clone())) {
        return f;
    }
    let face = load(&wanted).unwrap_or_else(|| {
        eprintln!("[meteor-client] Failed to load font: {} {}", wanted.family, wanted.style);
        Face::new(BUILTIN[DEFAULT]).expect("the default font")
    });
    let face = Rc::new(face);
    FONTS.with_borrow_mut(|f| f.face = Some((wanted, face.clone())));
    face
}

/// The current face at `height` pixels.
pub fn font(height: i32) -> Font {
    Font { face: face(), height }
}

/// `TextRenderer.get()` between `begin` and `end`: the custom font, or vanilla's.
#[derive(Clone)]
pub enum Writer {
    /// `CustomTextRenderer`: the font, its scale against 27 pixels, and what is left to scale by.
    Custom { font: Font, font_scale: f64, scale: f64 },
    /// `VanillaTextRenderer`: its scale.
    Vanilla(f64),
}

/// `Config.customFont`.
pub fn custom() -> bool {
    crate::systems::config::get().custom_font.get()
}

impl Writer {
    fn step(i: usize, scale: f64) -> Writer {
        let font = font((27.0 * (i as f64 * 0.5 + 1.0)).round() as i32);
        let font_scale = font.height as f64 / 27.0;
        Writer::Custom { font, font_scale, scale: 1.0 + (scale - font_scale) / font_scale }
    }
    pub fn begin(scale: f64) -> Writer {
        if !custom() {
            return Writer::Vanilla(scale * 2.0);
        }
        let a = (scale * 10.0).floor() / 10.0;
        let i = [3.0, 2.5, 2.0, 1.5].iter().position(|&s| a >= s).map_or(0, |i| 4 - i);
        Self::step(i, scale)
    }
    /// `begin(.., scale, false, true)`.
    pub fn begin_big(scale: f64) -> Writer {
        if custom() { Self::step(4, scale) } else { Writer::Vanilla(scale * 2.0) }
    }
    /// How it measures while it is not drawing.
    pub fn idle() -> Writer {
        if custom() { Self::step(0, 1.0) } else { Writer::Vanilla(2.0) }
    }
    pub fn width(&self, text: &str, shadow: bool) -> f64 {
        let more = shadow as i32 as f64;
        match self {
            _ if text.is_empty() => 0.0,
            Writer::Custom { font, scale, .. } => (font.width(text) + more) * scale / 1.5,
            Writer::Vanilla(scale) => (super::vanilla_width(text) + more) * scale,
        }
    }
    pub fn height(&self, shadow: bool) -> f64 {
        let more = shadow as i32 as f64;
        match self {
            Writer::Custom { font, scale, .. } => (font.height as f64 + 1.0 + more) * scale / 1.5,
            Writer::Vanilla(scale) => (9.0 + more) * scale,
        }
    }
    /// Returns the x after the text.
    pub fn render(&self, r: &mut Renderer, text: &str, x: f64, y: f64, color: Col, shadow: bool) -> f64 {
        match self {
            Writer::Custom { font, font_scale, scale } => {
                let k = scale / 1.5;
                if shadow {
                    let by = font_scale * scale / 1.5;
                    let under = Col::rgba(60, 60, 60, (color.a as f64 / 255.0 * 180.0) as i32);
                    r.glyphs(font, text, x + by, y + by, under, k);
                }
                r.glyphs(font, text, x, y, color, k)
            }
            Writer::Vanilla(s) => {
                let (x, y) = (x + 0.5 * s, y + 0.5 * s);
                r.push(vec![PoseOp::Scale(*s as f32, *s as f32)]);
                r.vanilla_line(Text::literal(text), (x / s) as i32, (y / s) as i32, color, true);
                r.pop();
                (x / s + super::vanilla_width(text) - 1.0) * s
            }
        }
    }
}

/// A line of glyphs in window pixels.
pub struct Line {
    pub font: Font,
    /// What `Font.render` is given, times the pose's scale.
    pub scale: f64,
    pub glyphs: Vec<(char, [f64; 2])>,
    pub argb: u32,
    /// Its scale and place change from frame to frame (nametags): fewer pictures are kept.
    pub moving: bool,
}

/// Draws a line from the atlas; glyphs that are new to it show from the next frame on.
pub fn draw(draw: &mut dyn DrawContext, line: &Line, gs: f64) {
    FONTS.with_borrow_mut(|f| {
        let (scale, steps) = if line.moving {
            // steps of two in a hundred, a quarter of a pixel at most
            (((line.scale.log2() * 32.0).round() / 32.0).exp2() as f32, MOVING)
        } else {
            (line.scale as f32, STILL)
        };
        let font = &line.font;
        let mut missing = false;
        for &(c, at) in &line.glyphs {
            let place = at.map(|v| (v * steps).round() / steps);
            let pen = place.map(f64::floor);
            let phase = [0, 1].map(|i| ((place[i] - pen[i]) * STILL) as u8);
            let key = Key { face: font.face.id, height: font.height, scale: scale.to_bits(), c, phase };
            let slot = match f.atlas.slots.get(&key) {
                Some(s) => *s,
                None => {
                    let s = f.atlas.make(font, key);
                    f.atlas.slots.insert(key, s);
                    s
                }
            };
            let Some(mut slot) = slot else { continue };
            let mut grow = 1.0;
            if !slot.ready {
                missing = true;
                let Some(old) = f.atlas.last.get(&(key.face, c)) else { continue };
                grow = (slot.pixels / old.pixels) as f64;
                slot = *old;
            }
            let g = |v: f64| (v / gs) as f32;
            let src = [slot.at[0] as f32, slot.at[1] as f32, slot.size[0] as f32, slot.size[1] as f32];
            let to = [0, 1].map(|i| pen[i] + slot.offset[i] as f64 * grow);
            let dst = [g(to[0]), g(to[1]), g(slot.size[0] as f64 * grow), g(slot.size[1] as f64 * grow)];
            draw.sprite(PAGE_IDS[slot.page], src, dst, Some(line.argb));
        }
        if missing && !std::mem::replace(&mut f.uploading, true) {
            super::later_quietly(|host| {
                FONTS.with_borrow_mut(|f| {
                    f.uploading = false;
                    f.atlas.upload(host);
                });
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_built_in_fonts() {
        let info: Vec<_> = BUILTIN.iter().map(|b| font_info(&mut std::io::Cursor::new(*b)).unwrap()).collect();
        let names: Vec<&str> = info.iter().map(|i| i.0.as_str()).collect();
        assert_eq!(names, BUILTIN_NAMES);
        let font = Font { face: Rc::new(Face::new(BUILTIN[DEFAULT]).unwrap()), height: 27 };
        assert!((font.width("Meteor") - 6.0 * 27.0 * 0.5).abs() < 27.0);
        // a glyph has ink, and moving it half a pixel moves the ink but keeps its amount
        let b = font.bitmap('o').unwrap();
        let ink = |p: [f32; 2]| b.sampled(1.0 / 1.5, p).2.iter().map(|a| *a as f64).sum::<f64>();
        let (a, c) = (ink([0.0, 0.0]), ink([0.5, 0.0]));
        assert!(a > 1000.0 && (a / c - 1.0).abs() < 0.05, "{a} {c}");
        assert!(font.bitmap(' ').is_none());
    }
}
