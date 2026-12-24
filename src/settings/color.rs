//! `SettingColor`, and `RainbowColors` which recolours the rainbow ones.
use crate::nbt::Compound;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingColor {
    pub r: i32,
    pub g: i32,
    pub b: i32,
    pub a: i32,
    pub rainbow: bool,
}

impl SettingColor {
    pub const fn new(r: i32, g: i32, b: i32) -> Self {
        Self::rgba(r, g, b, 255)
    }
    pub const fn rgba(r: i32, g: i32, b: i32, a: i32) -> Self {
        SettingColor { r, g, b, a, rainbow: false }
    }
    pub const fn rainbow(mut self) -> Self {
        self.rainbow = true;
        self
    }
    /// `Color.getPacked`: 0xAARRGGBB.
    pub fn argb(&self) -> u32 {
        ((self.a as u32 & 0xff) << 24) | ((self.r as u32 & 0xff) << 16) | ((self.g as u32 & 0xff) << 8) | (self.b as u32 & 0xff)
    }
    pub fn with_alpha(mut self, a: i32) -> Self {
        self.a = a;
        self
    }
    pub fn validate(&mut self) {
        for c in [&mut self.r, &mut self.g, &mut self.b, &mut self.a] {
            *c = (*c).clamp(0, 255);
        }
    }
    pub fn to_tag(self) -> Compound {
        let mut t = Compound::new();
        t.put_int("r", self.r).put_int("g", self.g).put_int("b", self.b).put_int("a", self.a);
        t.put_bool("rainbow", self.rainbow);
        t
    }
    pub fn from_tag(t: &Compound) -> Self {
        let mut c = Self::rgba(t.int_or("r", 0), t.int_or("g", 0), t.int_or("b", 0), t.int_or("a", 0));
        c.rainbow = t.bool_or("rainbow", false);
        c.validate();
        c
    }
}

/// `RainbowColors.GLOBAL`: a hue that steps by `rainbow-speed / 100` per tick.
#[derive(Clone, Copy)]
pub struct Rainbow {
    pub rgb: [i32; 3],
}

impl Default for Rainbow {
    fn default() -> Self {
        Rainbow { rgb: [255, 0, 0] }
    }
}

impl Rainbow {
    /// `RainbowColor.getNext`.
    pub fn step(&mut self, speed: f64) {
        if speed <= 0.0 {
            return;
        }
        let h = rgb_to_hue(self.rgb) + speed as f32;
        self.rgb = hsb_to_rgb(h, 1.0, 1.0);
    }
}

fn rgb_to_hue([r, g, b]: [i32; 3]) -> f32 {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    if max == min {
        return 0.0;
    }
    let d = (max - min) as f32;
    let (rc, gc, bc) = ((max - r) as f32 / d, (max - g) as f32 / d, (max - b) as f32 / d);
    let h = if r == max { bc - gc } else if g == max { 2.0 + rc - bc } else { 4.0 + gc - rc } / 6.0;
    if h < 0.0 { h + 1.0 } else { h }
}

/// `java.awt.Color.RGBtoHSB`.
pub fn rgb_to_hsb(c: crate::renderer::Color) -> [f32; 3] {
    let (max, min) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
    let spread = (max - min) as f32;
    let brightness = max as f32 / 255.0;
    if max == 0 || max == min {
        return [0.0, 0.0, brightness];
    }
    let [r, g, b] = [c.r, c.g, c.b].map(|v| (max - v) as f32 / spread);
    let hue = if c.r == max {
        b - g
    } else if c.g == max {
        2.0 + r - b
    } else {
        4.0 + g - r
    } / 6.0;
    [if hue < 0.0 { hue + 1.0 } else { hue }, spread / max as f32, brightness]
}

/// `java.awt.Color.HSBtoRGB`.
pub fn hsb_to_rgb(hue: f32, s: f32, v: f32) -> [i32; 3] {
    let c = |x: f32| (x * 255.0 + 0.5) as i32;
    if s == 0.0 {
        return [c(v); 3];
    }
    let h = (hue - hue.floor()) * 6.0;
    let f = h - h.floor();
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let (r, g, b) = match h as i32 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [c(r), c(g), c(b)]
}
