//! The value types of Meteor's `*Setting` classes and a constructor for each.
use super::{Def, Keybind, Kind, ListOf, SettingColor, Value};
use crate::nbt::{Compound, Tag};

impl Value for bool {
    fn save(&self, _: &Kind, t: &mut Compound) {
        t.put_bool("value", *self);
    }
    fn load(_: &Self, _: &Kind, t: &Compound) -> Self {
        t.bool_or("value", false)
    }
    fn parse(current: &Self, _: &Kind, s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            "toggle" => Some(!current),
            _ => None,
        }
    }
}
/// `BoolSetting`
pub fn boolean(name: &'static str, description: &'static str, default: bool) -> Def<bool> {
    Def::new(name, description, default, Kind::Bool)
}

impl Value for i32 {
    fn save(&self, _: &Kind, t: &mut Compound) {
        t.put_int("value", *self);
    }
    fn load(_: &Self, _: &Kind, t: &Compound) -> Self {
        t.int_or("value", 0)
    }
    fn parse(_: &Self, _: &Kind, s: &str) -> Option<Self> {
        s.trim().parse().ok()
    }
    fn valid(&mut self, kind: &Kind) -> bool {
        !matches!(kind, Kind::Int { min, max, .. } if (*self as i64) < *min || (*self as i64) > *max)
    }
}
/// `IntSetting`
pub fn int(name: &'static str, description: &'static str, default: i32) -> Def<i32> {
    let kind = Kind::Int { min: i32::MIN.into(), max: i32::MAX.into(), slider_min: 0, slider_max: 10, no_slider: false };
    Def::new(name, description, default, kind)
}

impl Value for i64 {
    fn save(&self, _: &Kind, t: &mut Compound) {
        t.put("value", Tag::Long(*self));
    }
    fn load(_: &Self, _: &Kind, t: &Compound) -> Self {
        t.long_or("value", 0)
    }
    fn parse(_: &Self, _: &Kind, s: &str) -> Option<Self> {
        s.trim().parse().ok()
    }
}
/// `LongSetting`
pub fn long(name: &'static str, description: &'static str, default: i64) -> Def<i64> {
    let kind = Kind::Int { min: i64::MIN, max: i64::MAX, slider_min: 0, slider_max: 10, no_slider: false };
    Def::new(name, description, default, kind)
}

impl Value for f64 {
    fn save(&self, _: &Kind, t: &mut Compound) {
        t.put_double("value", *self);
    }
    fn load(_: &Self, _: &Kind, t: &Compound) -> Self {
        t.double_or("value", 0.0)
    }
    fn parse(_: &Self, _: &Kind, s: &str) -> Option<Self> {
        s.trim().parse().ok()
    }
    fn valid(&mut self, kind: &Kind) -> bool {
        !matches!(kind, Kind::Double { min, max, .. } if *self < *min || *self > *max)
    }
}
/// `DoubleSetting`
pub fn double(name: &'static str, description: &'static str, default: f64) -> Def<f64> {
    let kind = Kind::Double {
        min: f64::NEG_INFINITY,
        max: f64::INFINITY,
        slider_min: 0.0,
        slider_max: 10.0,
        decimal_places: 3,
        on_slider_release: false,
        no_slider: false,
    };
    Def::new(name, description, default, kind)
}

impl Value for String {
    fn save(&self, _: &Kind, t: &mut Compound) {
        t.put_str("value", self.clone());
    }
    fn load(_: &Self, _: &Kind, t: &Compound) -> Self {
        t.str_or("value", "").to_owned()
    }
    fn parse(_: &Self, kind: &Kind, s: &str) -> Option<Self> {
        match *kind {
            Kind::Id(of) if super::text::registry(of).is_some() => super::text::known_id(of, s),
            _ => Some(s.to_owned()),
        }
    }
}
/// `StringSetting`
pub fn string(name: &'static str, description: &'static str, default: &str) -> Def<String> {
    Def::new(name, description, default.to_owned(), Kind::String)
}
/// `BlockSetting`, `ItemSetting`, `PotionSetting`, `ProvidedStringSetting`: an id or name.
pub fn id(of: ListOf, name: &'static str, description: &'static str, default: &str) -> Def<String> {
    Def::new(name, description, default.to_owned(), Kind::Id(of))
}

/// `"stone"` -> `"minecraft:stone"`, as `Identifier` reads it.
pub fn namespaced(s: &str) -> String {
    let s = s.trim();
    if s.contains(':') { s.to_owned() } else { format!("minecraft:{s}") }
}

impl Value for Vec<String> {
    fn save(&self, kind: &Kind, t: &mut Compound) {
        let key = if matches!(kind, Kind::List(ListOf::Module)) { "modules" } else { "value" };
        t.put(key, Tag::list(self.iter().map(|s| Tag::str(s.clone())).collect()));
    }
    fn load(_: &Self, kind: &Kind, t: &Compound) -> Self {
        t.strings(if matches!(kind, Kind::List(ListOf::Module)) { "modules" } else { "value" })
    }
    fn parse(_: &Self, kind: &Kind, s: &str) -> Option<Self> {
        let Kind::List(of) = *kind else { return Some(s.split(',').map(namespaced).collect()) };
        let mut out: Vec<String> = Vec::new();
        for v in s.split(',') {
            match of {
                ListOf::Strings => out.push(v.trim().to_owned()),
                ListOf::Module => out.extend(crate::modules::get(v.trim()).map(|m| m.info.name.to_owned())),
                ListOf::PacketType | ListOf::ClientPacket | ListOf::ServerPacket => {
                    out.extend(crate::client::packet(v.trim()).filter(|p| of.has_packet(p)));
                }
                ListOf::EntityType => match super::text::known_id(of, v) {
                    Some(id) => out.push(id),
                    None => out.extend(super::text::group(&v.trim().to_lowercase())),
                },
                _ => out.extend(super::text::known_id(of, v)),
            }
        }
        Some(out)
    }
}
/// `*ListSetting` over registry ids, module names or packet names, in saved order.
pub fn list(of: ListOf, name: &'static str, description: &'static str, default: &[&str]) -> Def<Vec<String>> {
    Def::new(name, description, default.iter().map(|s| (*s).to_owned()).collect(), Kind::List(of))
}
/// `StringListSetting`
pub fn strings(name: &'static str, description: &'static str, default: &[&str]) -> Def<Vec<String>> {
    list(ListOf::Strings, name, description, default)
}

impl Value for SettingColor {
    fn save(&self, _: &Kind, t: &mut Compound) {
        t.put("value", Tag::Compound(self.to_tag()));
    }
    fn load(_: &Self, _: &Kind, t: &Compound) -> Self {
        SettingColor::from_tag(&t.compound("value"))
    }
    fn parse(_: &Self, _: &Kind, s: &str) -> Option<Self> {
        let v: Vec<i32> = s.split(' ').map(|p| p.parse()).collect::<Result<_, _>>().ok()?;
        (v.len() >= 4).then(|| SettingColor::rgba(v[0], v[1], v[2], v[3]))
    }
    fn valid(&mut self, _: &Kind) -> bool {
        self.validate();
        true
    }
    fn update_rainbow(&mut self, [r, g, b]: [i32; 3]) {
        if self.rainbow {
            (self.r, self.g, self.b) = (r, g, b);
        }
    }
}
/// `ColorSetting`
pub fn color(name: &'static str, description: &'static str, default: SettingColor) -> Def<SettingColor> {
    Def::new(name, description, default, Kind::Color)
}

impl Value for Vec<SettingColor> {
    fn save(&self, _: &Kind, t: &mut Compound) {
        t.put("value", Tag::list(self.iter().map(|c| Tag::Compound(c.to_tag())).collect()));
    }
    fn load(_: &Self, _: &Kind, t: &Compound) -> Self {
        t.list("value").iter().filter_map(Tag::as_compound).map(SettingColor::from_tag).collect()
    }
    /// `r,g,b,a;...`, up to the first that is wrong.
    fn parse(_: &Self, _: &Kind, s: &str) -> Option<Self> {
        let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        let one = |c: &str| {
            let v: Vec<&str> = c.split(',').collect();
            let n = |i: usize| v.get(i)?.parse::<i32>().ok();
            Some(SettingColor::rgba(n(0)?, n(1)?, n(2)?, n(3)?))
        };
        Some(s.split(';').map_while(one).collect())
    }
    fn update_rainbow(&mut self, rgb: [i32; 3]) {
        self.iter_mut().for_each(|c| c.update_rainbow(rgb));
    }
}
/// `ColorListSetting`
pub fn colors(name: &'static str, description: &'static str, default: &[SettingColor]) -> Def<Vec<SettingColor>> {
    Def::new(name, description, default.to_vec(), Kind::ColorList)
}

impl Value for Keybind {
    fn save(&self, _: &Kind, t: &mut Compound) {
        t.put("value", Tag::Compound(self.to_tag()));
    }
    fn load(current: &Self, _: &Kind, t: &Compound) -> Self {
        let mut k = current.clone();
        k.from_tag(&t.compound("value"));
        k
    }
    fn parse(_: &Self, _: &Kind, s: &str) -> Option<Self> {
        Some(Keybind::from_code(s.trim().parse().ok()?))
    }
}
/// `KeybindSetting`; add `.action(..)` for the Java builder's `action`.
pub fn keybind(name: &'static str, description: &'static str, default: Keybind) -> Def<Keybind> {
    Def::new(name, description, default, Kind::Keybind)
}

impl Value for [i32; 3] {
    fn save(&self, _: &Kind, t: &mut Compound) {
        t.put("value", Tag::IntArray(self.to_vec()));
    }
    fn load(current: &Self, _: &Kind, t: &Compound) -> Self {
        match t.get("value") {
            Some(Tag::IntArray(v)) if v.len() >= 3 => [v[0], v[1], v[2]],
            _ => *current,
        }
    }
    fn parse(_: &Self, _: &Kind, s: &str) -> Option<Self> {
        s.split(',').map(|v| v.parse().ok()).collect::<Option<Vec<i32>>>()?.try_into().ok()
    }
}
/// `BlockPosSetting`
pub fn block_pos(name: &'static str, description: &'static str, default: [i32; 3]) -> Def<[i32; 3]> {
    Def::new(name, description, default, Kind::BlockPos)
}

impl Value for [f64; 3] {
    fn save(&self, _: &Kind, t: &mut Compound) {
        let mut v = Compound::new();
        v.put_double("x", self[0]).put_double("y", self[1]).put_double("z", self[2]);
        t.put("value", Tag::Compound(v));
    }
    fn load(_: &Self, _: &Kind, t: &Compound) -> Self {
        let v = t.compound("value");
        [v.double_or("x", 0.0), v.double_or("y", 0.0), v.double_or("z", 0.0)]
    }
    fn parse(_: &Self, _: &Kind, s: &str) -> Option<Self> {
        let mut v = s.split(' ').map(|v| v.parse().ok());
        Some([v.next()??, v.next()??, v.next()??])
    }
    fn valid(&mut self, kind: &Kind) -> bool {
        !matches!(kind, Kind::Vector3d { min, max, .. } if self.iter().any(|v| v < min || v > max))
    }
}
/// `Vector3dSetting`
pub fn vector3d(name: &'static str, description: &'static str, default: [f64; 3]) -> Def<[f64; 3]> {
    let kind = Kind::Vector3d {
        min: f64::NEG_INFINITY,
        max: f64::INFINITY,
        slider_min: 0.0,
        slider_max: 10.0,
        decimal_places: 3,
        on_slider_release: false,
        no_slider: false,
    };
    Def::new(name, description, default, kind)
}

/// A file's absolute path.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FilePath(pub String);
impl FilePath {
    pub fn path(&self) -> &std::path::Path {
        std::path::Path::new(&self.0)
    }
    pub fn exists(&self) -> bool {
        self.path().exists()
    }
    /// `getName()`, or that there is no such file.
    pub fn label(&self) -> String {
        match self.path().file_name() {
            Some(name) if self.exists() => name.to_string_lossy().into_owned(),
            _ => "No file selected.".to_owned(),
        }
    }
    fn absolute(path: &str) -> FilePath {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.into());
        FilePath(path.to_string_lossy().into_owned())
    }
}
impl Value for FilePath {
    fn save(&self, _: &Kind, t: &mut Compound) {
        t.put_str("file", self.0.clone());
    }
    fn load(current: &Self, _: &Kind, t: &Compound) -> Self {
        t.get("file").and_then(Tag::as_str).map(FilePath::absolute).filter(|f| f.path().is_file()).unwrap_or_else(|| current.clone())
    }
    fn parse(_: &Self, _: &Kind, s: &str) -> Option<Self> {
        Some(FilePath::absolute(s)).filter(|f| f.path().is_file())
    }
    fn valid(&mut self, _: &Kind) -> bool {
        self.path().is_file()
    }
}
/// `FileSetting`: a file of Meteor's folder by default; extensions like `txt;json` or `*`.
pub fn file(name: &'static str, description: &'static str, default: &str, filter: &'static str) -> Def<FilePath> {
    let default = std::path::Path::new(crate::systems::FOLDER).join(default);
    Def::new(name, description, FilePath::absolute(&default.to_string_lossy()), Kind::File(filter))
}

#[derive(Clone, Debug, PartialEq)]
pub struct FontFace {
    pub family: String,
    /// `FontInfo.Type`: `Regular`, `Bold`, `Italic`, `BoldItalic`.
    pub style: String,
}
impl Value for FontFace {
    fn save(&self, _: &Kind, t: &mut Compound) {
        t.put_str("family", self.family.clone()).put_str("type", self.style.clone());
    }
    fn load(current: &Self, _: &Kind, t: &Compound) -> Self {
        FontFace { family: t.str_or("family", &current.family).to_owned(), style: t.str_or("type", &current.style).to_owned() }
    }
    /// `Family-Type`, of the families the GUI has.
    fn parse(_: &Self, _: &Kind, s: &str) -> Option<Self> {
        let s = s.replace(' ', "");
        let (family, style) = s.split_once('-')?;
        if style.contains('-') || !["Regular", "Bold", "Italic", "BoldItalic"].contains(&style) {
            return None;
        }
        let family = crate::gui::theme::families().into_iter().find(|f| f.replace(' ', "") == family)?;
        Some(FontFace { family, style: style.to_owned() })
    }
}
/// `FontFaceSetting`
pub fn font_face(name: &'static str, description: &'static str, family: &str) -> Def<FontFace> {
    Def::new(name, description, FontFace { family: family.to_owned(), style: "Regular".to_owned() }, Kind::FontFace)
}

/// `Object2IntMap<StatusEffect>` as id -> amplifier.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AmplifierMap(pub std::collections::BTreeMap<String, i32>);
impl Value for AmplifierMap {
    fn save(&self, _: &Kind, t: &mut Compound) {
        let mut v = Compound::new();
        self.0.iter().for_each(|(k, a)| {
            v.put_int(k, *a);
        });
        t.put("value", Tag::Compound(v));
    }
    fn load(_: &Self, _: &Kind, t: &Compound) -> Self {
        let v = t.compound("value");
        AmplifierMap(v.0.iter().filter_map(|(k, a)| Some((k.clone(), a.as_i64()? as i32))).collect())
    }
    /// `effect level,...`, up to the first that is wrong.
    fn parse(_: &Self, _: &Kind, s: &str) -> Option<Self> {
        let one = |v: &str| {
            let mut parts = v.split(' ');
            let id = super::text::known_id(ListOf::StatusEffect, parts.next()?)?;
            Some((id, parts.next()?.parse().ok()?))
        };
        Some(AmplifierMap(s.split(',').map_while(one).collect()))
    }
}
/// `StatusEffectAmplifierMapSetting`
pub fn amplifier_map(name: &'static str, description: &'static str, default: AmplifierMap) -> Def<AmplifierMap> {
    Def::new(name, description, default, Kind::AmplifierMap)
}

/// `BlockDataSetting`: block id -> the data class's compound (e.g. `ESPBlockData.toTag`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BlockData(pub Compound);
impl Value for BlockData {
    fn save(&self, _: &Kind, t: &mut Compound) {
        t.put("value", Tag::Compound(self.0.clone()));
    }
    fn load(_: &Self, _: &Kind, t: &Compound) -> Self {
        BlockData(t.compound("value"))
    }
    fn parse(_: &Self, _: &Kind, _: &str) -> Option<Self> {
        Some(BlockData::default())
    }
}
/// `BlockDataSetting`
pub fn block_data(name: &'static str, description: &'static str) -> Def<BlockData> {
    Def::new(name, description, BlockData::default(), Kind::BlockData)
}

/// `GenericSetting`: one data compound.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Generic(pub Compound);
impl Value for Generic {
    fn save(&self, _: &Kind, t: &mut Compound) {
        t.put("value", Tag::Compound(self.0.clone()));
    }
    fn load(_: &Self, _: &Kind, t: &Compound) -> Self {
        Generic(t.compound("value"))
    }
}
/// `GenericSetting`
pub fn generic(name: &'static str, description: &'static str, default: Generic) -> Def<Generic> {
    Def::new(name, description, default, Kind::Generic)
}

/// A Java enum used in an `EnumSetting`; the second string of each pair is the Java `toString()`.
#[macro_export]
macro_rules! meteor_enum {
    ($(#[$m:meta])* $vis:vis enum $name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        $vis enum $name { $($variant),+ }
        impl $crate::settings::Value for $name {
            fn save(&self, _: &$crate::settings::Kind, t: &mut $crate::nbt::Compound) {
                t.put_str("value", self.text());
            }
            fn load(current: &Self, k: &$crate::settings::Kind, t: &$crate::nbt::Compound) -> Self {
                Self::parse(current, k, t.str_or("value", "")).unwrap_or(*current)
            }
            fn parse(_: &Self, _: &$crate::settings::Kind, s: &str) -> Option<Self> {
                [$(Self::$variant),+].into_iter().find(|v| v.text().eq_ignore_ascii_case(s))
            }
        }
        impl $name {
            pub const NAMES: &'static [&'static str] = &[$($text),+];
            pub fn text(self) -> &'static str { match self { $(Self::$variant => $text),+ } }
            /// `EnumSetting`
            pub fn setting(name: &'static str, description: &'static str, default: Self) -> $crate::settings::Def<Self> {
                $crate::settings::Def::new(name, description, default, $crate::settings::Kind::Enum(Self::NAMES))
            }
        }
    };
}
