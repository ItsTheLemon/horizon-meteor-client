//! `meteordevelopment.meteorclient.settings`. A [`Setting<T>`] is a cheap handle: the module keeps one
//! to read the value, its group keeps the same one (as [`AnySetting`]) for NBT, commands and the GUI.
pub mod color;
pub mod keybind;
pub mod text;
mod types;
pub use color::SettingColor;
pub use keybind::Keybind;
pub use types::*;

use crate::nbt::{Compound, Tag};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What a setting holds and what the GUI needs to draw its widget.
#[derive(Clone, Debug)]
pub enum Kind {
    Bool,
    Int { min: i64, max: i64, slider_min: i64, slider_max: i64, no_slider: bool },
    Double { min: f64, max: f64, slider_min: f64, slider_max: f64, decimal_places: u32, on_slider_release: bool, no_slider: bool },
    Enum(&'static [&'static str]),
    String,
    Color,
    ColorList,
    Keybind,
    BlockPos,
    Vector3d { min: f64, max: f64, slider_min: f64, slider_max: f64, decimal_places: u32, on_slider_release: bool, no_slider: bool },
    /// A list of names picked from a registry or other source.
    List(ListOf),
    /// One id (`BlockSetting`, `ItemSetting`, `PotionSetting`, `ProvidedStringSetting`).
    Id(ListOf),
    FontFace,
    /// `CustomKeyListSetting`.
    Keys,
    /// `FileSetting`, with its filter.
    File(&'static str),
    /// id -> int (`StatusEffectAmplifierMapSetting`).
    AmplifierMap,
    /// id -> data compound (`BlockDataSetting`).
    BlockData,
    /// `GenericSetting`: one data compound.
    Generic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListOf {
    Block,
    Item,
    EntityType,
    Enchantment,
    Module,
    /// `PacketListSetting`, with `.clientbound()` or `.serverbound()` or neither.
    PacketType,
    ClientPacket,
    ServerPacket,
    ParticleType,
    ScreenHandler,
    SoundEvent,
    StatusEffect,
    BlockEntityType,
    Potion,
    Strings,
}

impl ListOf {
    /// Whether a packet list offers this packet.
    pub fn has_packet(self, id: &str) -> bool {
        match self {
            ListOf::ClientPacket => id.starts_with("clientbound/"),
            ListOf::ServerPacket => id.starts_with("serverbound/"),
            _ => true,
        }
    }
}

/// How a `StringSetting`'s text box looks: `placeholder`, `filter`, `wide()` and the Starscript renderer.
#[derive(Clone, Copy, Default)]
pub struct TextStyle {
    pub placeholder: &'static str,
    pub filter: Option<fn(&str, usize, char) -> bool>,
    pub wide: bool,
    pub starscript: bool,
}

pub trait Value: Clone + PartialEq + 'static {
    /// `save(tag)`: writes its own keys (usually `value`).
    fn save(&self, kind: &Kind, tag: &mut Compound);
    /// `load(tag)`: the value the tag gives; `current` for what it does not say.
    fn load(current: &Self, kind: &Kind, tag: &Compound) -> Self;
    /// `parseImpl`, for commands.
    fn parse(_current: &Self, _kind: &Kind, _text: &str) -> Option<Self> {
        None
    }
    /// `isValueValid`.
    fn valid(&mut self, _kind: &Kind) -> bool {
        true
    }
    /// The value after `resetImpl`, where that is not the default.
    fn initial(default: &Self) -> Self {
        default.clone()
    }
    /// `SettingColor.update()` on rainbow colours.
    fn update_rainbow(&mut self, _rgb: [i32; 3]) {}
}

type Visible = Box<dyn Fn() -> bool>;

/// The Java builder.
/// `BlockListSetting`/`ItemListSetting.filter`, `EntityTypeListSetting.onlyAttackable`: what the picker offers.
pub type Filter = fn(&dyn mod_api::ClientHost, &str) -> bool;

pub struct Def<T: Value> {
    name: &'static str,
    description: &'static str,
    default: T,
    kind: Kind,
    visible: Option<Visible>,
    on_changed: Option<Box<dyn Fn(&T)>>,
    on_activated: Option<Box<dyn Fn(&Setting<T>)>>,
    action: Option<Rc<dyn Fn()>>,
    filter: Option<Filter>,
    text: TextStyle,
}

impl<T: Value> Def<T> {
    pub fn new(name: &'static str, description: &'static str, default: T, kind: Kind) -> Self {
        Def { name, description, default, kind, visible: None, on_changed: None, on_activated: None, action: None, filter: None, text: TextStyle::default() }
    }
    pub fn visible(mut self, f: impl Fn() -> bool + 'static) -> Self {
        self.visible = Some(Box::new(f));
        self
    }
    pub fn on_changed(mut self, f: impl Fn(&T) + 'static) -> Self {
        self.on_changed = Some(Box::new(f));
        self
    }
    pub fn on_module_activated(mut self, f: impl Fn(&Setting<T>) + 'static) -> Self {
        self.on_activated = Some(Box::new(f));
        self
    }
    /// `KeybindSetting.action`: run when the key is released while the module is on.
    pub fn action(mut self, f: impl Fn() + 'static) -> Self {
        self.action = Some(Rc::new(f));
        self
    }
    /// `filter(predicate)`: the ids the setting's picker shows.
    pub fn filter(mut self, f: Filter) -> Self {
        self.filter = Some(f);
        self
    }
    pub fn text(mut self, f: impl FnOnce(&mut TextStyle)) -> Self {
        f(&mut self.text);
        self
    }
    /// `renderer(StarscriptTextBoxRenderer.class)`
    pub fn starscript(self) -> Self {
        self.text(|t| t.starscript = true)
    }
    /// `range(min, max)`: the allowed values.
    pub fn range(mut self, lo: impl Into<f64>, hi: impl Into<f64>) -> Self {
        let (lo, hi) = (lo.into(), hi.into());
        match &mut self.kind {
            Kind::Int { min, max, .. } => (*min, *max) = (lo.min(hi) as i64, lo.max(hi) as i64),
            Kind::Double { min, max, .. } | Kind::Vector3d { min, max, .. } => (*min, *max) = (lo.min(hi), lo.max(hi)),
            _ => {}
        }
        self
    }
    pub fn min(mut self, v: impl Into<f64>) -> Self {
        let v = v.into();
        match &mut self.kind {
            Kind::Int { min, .. } => *min = v as i64,
            Kind::Double { min, .. } | Kind::Vector3d { min, .. } => *min = v,
            _ => {}
        }
        self
    }
    pub fn max(mut self, v: impl Into<f64>) -> Self {
        let v = v.into();
        match &mut self.kind {
            Kind::Int { max, .. } => *max = v as i64,
            Kind::Double { max, .. } | Kind::Vector3d { max, .. } => *max = v,
            _ => {}
        }
        self
    }
    pub fn slider_min(mut self, v: impl Into<f64>) -> Self {
        let v = v.into();
        match &mut self.kind {
            Kind::Int { slider_min, .. } => *slider_min = v as i64,
            Kind::Double { slider_min, .. } | Kind::Vector3d { slider_min, .. } => *slider_min = v,
            _ => {}
        }
        self
    }
    pub fn slider_max(mut self, v: impl Into<f64>) -> Self {
        let v = v.into();
        match &mut self.kind {
            Kind::Int { slider_max, .. } => *slider_max = v as i64,
            Kind::Double { slider_max, .. } | Kind::Vector3d { slider_max, .. } => *slider_max = v,
            _ => {}
        }
        self
    }
    pub fn slider(self, lo: impl Into<f64>, hi: impl Into<f64>) -> Self {
        self.slider_min(lo).slider_max(hi)
    }
    pub fn no_slider(mut self) -> Self {
        match &mut self.kind {
            Kind::Int { no_slider, .. } | Kind::Double { no_slider, .. } | Kind::Vector3d { no_slider, .. } => *no_slider = true,
            _ => {}
        }
        self
    }
    pub fn decimal_places(mut self, n: u32) -> Self {
        if let Kind::Double { decimal_places, .. } | Kind::Vector3d { decimal_places, .. } = &mut self.kind {
            *decimal_places = n;
        }
        self
    }
    pub fn on_slider_release(mut self) -> Self {
        if let Kind::Double { on_slider_release, .. } | Kind::Vector3d { on_slider_release, .. } = &mut self.kind {
            *on_slider_release = true;
        }
        self
    }
}

pub struct Inner<T: Value> {
    pub name: &'static str,
    pub title: String,
    pub description: &'static str,
    pub kind: Kind,
    default: T,
    value: RefCell<T>,
    visible: Option<Visible>,
    on_changed: Option<Box<dyn Fn(&T)>>,
    on_activated: Option<Box<dyn Fn(&Setting<T>)>>,
    action: Option<Rc<dyn Fn()>>,
    filter: Option<Filter>,
    text: TextStyle,
}

pub struct Setting<T: Value>(Rc<Inner<T>>);

impl<T: Value> Clone for Setting<T> {
    fn clone(&self) -> Self {
        Setting(self.0.clone())
    }
}

impl<T: Value> std::ops::Deref for Setting<T> {
    type Target = Inner<T>;
    fn deref(&self) -> &Inner<T> {
        &self.0
    }
}

impl<T: Value> Setting<T> {
    fn build(mut d: Def<T>) -> Self {
        match &mut d.kind {
            Kind::Int { min, max, slider_min, slider_max, .. } => {
                *slider_min = (*slider_min).max(*min);
                *slider_max = (*slider_max).min(*max);
            }
            Kind::Double { min, max, slider_min, slider_max, .. } | Kind::Vector3d { min, max, slider_min, slider_max, .. } => {
                *slider_min = slider_min.max(*min);
                *slider_max = slider_max.min(*max);
            }
            _ => {}
        }
        Setting(Rc::new(Inner {
            name: d.name,
            title: name_to_title(d.name),
            description: d.description,
            value: RefCell::new(T::initial(&d.default)),
            default: d.default,
            kind: d.kind,
            visible: d.visible,
            on_changed: d.on_changed,
            on_activated: d.on_activated,
            action: d.action,
            filter: d.filter,
            text: d.text,
        }))
    }
    pub fn get(&self) -> T {
        self.value.borrow().clone()
    }
    /// Read without cloning (lists, maps).
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self.value.borrow())
    }
    pub fn default_value(&self) -> &T {
        &self.default
    }
    pub fn set(&self, mut v: T) -> bool {
        if !v.valid(&self.kind) {
            return false;
        }
        *self.value.borrow_mut() = v;
        self.changed();
        true
    }
    pub fn changed(&self) {
        if let Some(f) = &self.on_changed {
            let v = self.get();
            f(&v);
        }
    }
}

/// The type-erased side of a setting.
pub trait AnySetting {
    fn name(&self) -> &'static str;
    fn title(&self) -> &str;
    fn description(&self) -> &'static str;
    fn kind(&self) -> &Kind;
    fn is_visible(&self) -> bool;
    fn was_changed(&self) -> bool;
    fn reset(&self);
    fn parse(&self, text: &str) -> bool;
    fn to_tag(&self) -> Compound;
    fn from_tag(&self, tag: &Compound);
    fn on_activated(&self);
    fn update_rainbow(&self, rgb: [i32; 3]);
    /// The `KeybindSetting` action, when `key` is its bind.
    fn key_action(&self, key: &str, modifiers: u32) -> Option<Rc<dyn Fn()>>;
    /// The list's filter, for its picker.
    fn filter(&self) -> Option<Filter>;
    fn text_style(&self) -> TextStyle;
    fn as_any(&self) -> &dyn Any;
    /// The value as `meteor.get_module_setting()` gives it.
    fn starscript(&self) -> crate::starscript::Value;
}

impl<T: Value> AnySetting for Setting<T> {
    fn name(&self) -> &'static str {
        self.name
    }
    fn title(&self) -> &str {
        &self.title
    }
    fn description(&self) -> &'static str {
        self.description
    }
    fn kind(&self) -> &Kind {
        &self.kind
    }
    fn is_visible(&self) -> bool {
        self.visible.as_ref().is_none_or(|f| f())
    }
    fn was_changed(&self) -> bool {
        *self.value.borrow() != self.default
    }
    fn reset(&self) {
        *self.value.borrow_mut() = T::initial(&self.default);
        self.changed();
    }
    fn parse(&self, text: &str) -> bool {
        let parsed = match self.kind {
            Kind::Generic => Some(self.default.clone()),
            _ => T::parse(&self.value.borrow(), &self.kind, text),
        };
        let Some(v) = parsed else { return false };
        self.set(v);
        true
    }
    fn to_tag(&self) -> Compound {
        let mut t = Compound::new();
        t.put_str("name", self.name);
        self.value.borrow().save(&self.kind, &mut t);
        t
    }
    fn from_tag(&self, tag: &Compound) {
        let v = T::load(&self.value.borrow(), &self.kind, tag);
        self.set(v);
        self.changed();
    }
    fn on_activated(&self) {
        if let Some(f) = &self.on_activated {
            f(self);
        }
    }
    fn update_rainbow(&self, rgb: [i32; 3]) {
        self.value.borrow_mut().update_rainbow(rgb);
    }
    fn key_action(&self, key: &str, modifiers: u32) -> Option<Rc<dyn Fn()>> {
        let action = self.action.as_ref()?;
        let bind = (&*self.value.borrow() as &dyn Any).downcast_ref::<Keybind>()?.matches(key, modifiers);
        bind.then(|| action.clone())
    }
    fn filter(&self) -> Option<Filter> {
        self.filter
    }
    fn text_style(&self) -> TextStyle {
        self.text
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn starscript(&self) -> crate::starscript::Value {
        let v = self.value.borrow();
        let v = &*v as &dyn Any;
        if let Some(b) = v.downcast_ref::<bool>() {
            (*b).into()
        } else if let Some(n) = v.downcast_ref::<i32>() {
            (*n).into()
        } else if let Some(n) = v.downcast_ref::<f64>() {
            (*n).into()
        } else if let Some(list) = v.downcast_ref::<Vec<SettingColor>>() {
            (list.len() as i32).into()
        } else if let Some(list) = v.downcast_ref::<Vec<String>>() {
            // Java keeps these three as sets, which print their members
            let member = |id: &String| match self.kind {
                Kind::List(ListOf::EntityType) => format!("entity.{}", id.replace(':', ".")),
                Kind::List(ListOf::Enchantment) => format!("ResourceKey[minecraft:enchantment / {id}]"),
                Kind::List(ListOf::ClientPacket | ListOf::ServerPacket) => id.clone(),
                _ => format!("class {id}"),
            };
            match self.kind {
                Kind::List(ListOf::EntityType | ListOf::Enchantment | ListOf::PacketType | ListOf::ClientPacket | ListOf::ServerPacket) => {
                    format!("[{}]", list.iter().map(member).collect::<Vec<_>>().join(", ")).into()
                }
                _ => (list.len() as i32).into(),
            }
        } else if let Some(s) = v.downcast_ref::<String>() {
            match self.kind {
                Kind::Id(ListOf::Block) => format!("Block{{{s}}}").into(),
                _ => s.as_str().into(),
            }
        } else if let Some(f) = v.downcast_ref::<FilePath>() {
            f.0.as_str().into()
        } else if let Some(n) = v.downcast_ref::<i64>() {
            n.to_string().into()
        } else if let Some(k) = v.downcast_ref::<Keybind>() {
            k.to_string().into()
        } else if let Some(c) = v.downcast_ref::<SettingColor>() {
            format!("{} {} {} {}", c.r, c.g, c.b, c.a).into()
        } else if let Some([x, y, z]) = v.downcast_ref::<[i32; 3]>() {
            format!("BlockPos{{x={x}, y={y}, z={z}}}").into()
        } else {
            self.to_tag().str_or("value", "").into()
        }
    }
}

pub struct SettingGroup {
    pub name: &'static str,
    pub section_expanded: Cell<bool>,
    settings: RefCell<Vec<Rc<dyn AnySetting>>>,
}

impl SettingGroup {
    pub fn add<T: Value>(&self, def: Def<T>) -> Setting<T> {
        let s = Setting::build(def);
        self.settings.borrow_mut().push(Rc::new(s.clone()));
        s
    }
    pub fn settings(&self) -> Vec<Rc<dyn AnySetting>> {
        self.settings.borrow().clone()
    }
    pub fn get(&self, name: &str) -> Option<Rc<dyn AnySetting>> {
        self.settings.borrow().iter().find(|s| s.name() == name).cloned()
    }
    pub fn was_changed(&self) -> bool {
        self.settings.borrow().iter().any(|s| s.was_changed())
    }
    fn to_tag(&self) -> Compound {
        let mut t = Compound::new();
        t.put_str("name", self.name);
        t.put_bool("sectionExpanded", self.section_expanded.get());
        let list: Vec<Tag> = self.settings().iter().filter(|s| s.was_changed()).map(|s| Tag::Compound(s.to_tag())).collect();
        if !list.is_empty() {
            t.put("settings", Tag::list(list));
        }
        t
    }
    fn from_tag(&self, tag: &Compound) {
        self.section_expanded.set(tag.bool_or("sectionExpanded", false));
        for t in tag.list("settings").iter().filter_map(Tag::as_compound) {
            if let Some(s) = self.get(t.str_or("name", "")) {
                s.from_tag(t);
            }
        }
    }
}

#[derive(Default)]
pub struct Settings {
    groups: RefCell<Vec<Rc<SettingGroup>>>,
}

impl Settings {
    pub fn group(&self, name: &'static str) -> Rc<SettingGroup> {
        self.group_expanded(name, true)
    }
    pub fn group_expanded(&self, name: &'static str, expanded: bool) -> Rc<SettingGroup> {
        let g = Rc::new(SettingGroup { name, section_expanded: Cell::new(expanded), settings: RefCell::default() });
        self.groups.borrow_mut().push(g.clone());
        g
    }
    /// `getDefaultGroup()`: "General", created on first use.
    pub fn default_group(&self) -> Rc<SettingGroup> {
        let found = self.groups.borrow().iter().find(|g| g.name == "General").cloned();
        found.unwrap_or_else(|| self.group("General"))
    }
    pub fn groups(&self) -> Vec<Rc<SettingGroup>> {
        self.groups.borrow().clone()
    }
    pub fn all(&self) -> Vec<Rc<dyn AnySetting>> {
        self.groups().iter().flat_map(|g| g.settings()).collect()
    }
    /// `get(name)`: case-insensitive, across groups.
    pub fn get(&self, name: &str) -> Option<Rc<dyn AnySetting>> {
        self.all().into_iter().find(|s| s.name().eq_ignore_ascii_case(name))
    }
    pub fn reset(&self) {
        self.all().iter().for_each(|s| s.reset());
    }
    pub fn on_activated(&self) {
        self.all().iter().for_each(|s| s.on_activated());
    }
    pub fn update_rainbow(&self, rgb: [i32; 3]) {
        self.all().iter().for_each(|s| s.update_rainbow(rgb));
    }
    pub fn to_tag(&self) -> Compound {
        let mut t = Compound::new();
        let groups: Vec<Tag> = self.groups().iter().filter(|g| g.was_changed()).map(|g| Tag::Compound(g.to_tag())).collect();
        if !groups.is_empty() {
            t.put("groups", Tag::list(groups));
        }
        t
    }
    pub fn from_tag(&self, tag: &Compound) {
        self.reset();
        for t in tag.list("groups").iter().filter_map(Tag::as_compound) {
            let name = t.str_or("name", "");
            if let Some(g) = self.groups().into_iter().find(|g| g.name == name) {
                g.from_tag(t);
            }
        }
    }
}

pub fn capitalize(word: &str) -> String {
    let mut c = word.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// `Utils.nameToTitle`.
pub fn name_to_title(name: &str) -> String {
    name.split('-').map(capitalize).collect::<Vec<_>>().join(" ")
}
