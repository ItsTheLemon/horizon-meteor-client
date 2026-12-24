//! `BaritoneSettings`: a wrapper around each of Baritone's settings, shown in the Baritone tab. A wrapper takes Baritone's
//! value only when the tab opens (`onActivated`), as in Java.
use super::Assume;
use super::descriptions::description;
use crate::settings::{ListOf, Setting, SettingColor, Settings, boolean, color, double, int, list, long, string};
use baritone::api;
use baritone::java::api::settings::AnySetting;
use baritone::java::api::utils::settings_util::SettingObject;
use baritone::java::mc::{Block, Color, Item};
use mod_api::ClientHost;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

struct Wrappers {
    settings: Rc<Settings>,
    /// Holds `noFall`, which is in no group of the tab.
    _apart: Settings,
    walk_on_water: Setting<bool>,
    walk_on_lava: Setting<bool>,
    step: Setting<bool>,
    no_fall: Setting<bool>,
}

thread_local! {
    static WRAPPERS: RefCell<Option<Rc<Wrappers>>> = const { RefCell::new(None) };
    static OPENING: Cell<bool> = const { Cell::new(false) };
}

/// `PathManagers.init`: once Baritone has read its settings file.
pub fn init(host: &dyn ClientHost) {
    if WRAPPERS.with_borrow(Option::is_none) {
        api::with(host, |_| {});
        wrappers();
    }
}

fn wrappers() -> Rc<Wrappers> {
    if let Some(w) = WRAPPERS.with_borrow(Clone::clone) {
        return w;
    }
    let w = Rc::new(create());
    WRAPPERS.set(Some(w.clone()));
    w
}

pub fn all() -> Rc<Settings> {
    wrappers().settings.clone()
}

fn wrapper(which: Assume) -> Setting<bool> {
    let w = wrappers();
    match which {
        Assume::WalkOnWater => &w.walk_on_water,
        Assume::WalkOnLava => &w.walk_on_lava,
        Assume::Step => &w.step,
        Assume::NoFall => &w.no_fall,
    }
    .clone()
}
pub fn get(which: Assume) -> bool {
    wrapper(which).get()
}
pub fn set(which: Assume, on: bool) {
    wrapper(which).set(on);
}

/// `SettingsUtil.save(BaritoneAPI.getSettings())`.
pub fn save(host: &dyn ClientHost) {
    api::save_settings(host);
}

/// `SETTING_MAX_VALUES`.
fn max(name: &str) -> f64 {
    if name == "pathCutoffFactor" { 1.0 } else { 10.0 }
}

type Raw = &'static dyn AnySetting;

fn put(s: Raw, value: SettingObject) {
    if !OPENING.get() {
        let _ = s.set_object(value);
    }
}

/// `wrapper.set((T) setting.value)` when the tab opens: Java hands Baritone's own object back, so for Baritone (which compares
/// by reference when it saves) nothing changed. Floats and colors are new objects in Java and go through `set`.
fn open<T: crate::settings::Value>(w: &Setting<T>, value: Option<T>) {
    if let Some(value) = value {
        OPENING.set(true);
        w.set(value);
        OPENING.set(false);
    }
}

/// `setting.value` of the wrapper's own type.
macro_rules! value {
    ($s:expr, $kind:ident) => {
        match $s.value_object() {
            Some(SettingObject::$kind(v)) => Some(v),
            _ => None,
        }
    };
}

fn ids(value: Option<SettingObject>) -> Vec<String> {
    let Some(SettingObject::List(all)) = value else { return Vec::new() };
    all.iter()
        .filter_map(|o| match o {
            SettingObject::Block(b) => Some(b.name().to_owned()),
            SettingObject::Item(i) => Some(i.name().to_owned()),
            _ => None,
        })
        .collect()
}

/// `createWrappers`.
fn create() -> Wrappers {
    let settings = Rc::new(Settings::default());
    let apart = Settings::default();
    let bools = settings.group("Checkboxes");
    let doubles = settings.group("Numbers");
    let ints = settings.group("Whole Numbers");
    let strings = settings.group("Strings");
    let colors = settings.group("Colors");
    let block_lists = settings.group("Block Lists");
    let item_lists = settings.group("Item Lists");
    let (mut walk_on_water, mut walk_on_lava, mut step, mut no_fall) = (None, None, None, None);
    for s in api::settings().all_settings() {
        let (Some(value), Some(default)) = (s.value_object(), s.default_object()) else { continue };
        let name = s.get_name();
        let text = description(name);
        match (value, default) {
            (SettingObject::Boolean(_), SettingObject::Boolean(d)) => {
                let w = bools.add(
                    boolean(name, text, d)
                        .on_changed(move |v| put(s, SettingObject::Boolean(*v)))
                        .on_module_activated(move |w| {
                            open(w, value!(s, Boolean));
                        }),
                );
                match name {
                    "assumeWalkOnWater" => walk_on_water = Some(w),
                    "assumeWalkOnLava" => walk_on_lava = Some(w),
                    "assumeStep" => step = Some(w),
                    _ => {}
                }
            }
            (SettingObject::Double(_), SettingObject::Double(d)) => {
                doubles.add(
                    double(name, text, d)
                        .max(max(name))
                        .slider_max(max(name))
                        .on_changed(move |v| put(s, SettingObject::Double(*v)))
                        .on_module_activated(move |w| {
                            open(w, value!(s, Double));
                        }),
                );
            }
            (SettingObject::Float(_), SettingObject::Float(d)) => {
                doubles.add(
                    double(name, text, f64::from(d))
                        .max(max(name))
                        .slider_max(max(name))
                        .on_changed(move |v| put(s, SettingObject::Float(*v as f32)))
                        .on_module_activated(move |w| {
                            value!(s, Float).map(|v| w.set(f64::from(v)));
                        }),
                );
            }
            (SettingObject::Integer(_), SettingObject::Integer(d)) => {
                let w = ints.add(
                    int(name, text, d)
                        .on_changed(move |v| put(s, SettingObject::Integer(*v)))
                        .on_module_activated(move |w| {
                            open(w, value!(s, Integer));
                        }),
                );
                if name == "maxFallHeightNoWater" {
                    let (set, get) = (w.clone(), w);
                    no_fall = Some(
                        apart.default_group().add(
                            boolean(name, text, false)
                                .on_changed(move |on| {
                                    let to = if *on { 159159 } else { *set.default_value() };
                                    set.set(to);
                                })
                                .on_module_activated(move |b| {
                                    b.set(get.get() >= 255);
                                }),
                        ),
                    );
                }
            }
            (SettingObject::Long(_), SettingObject::Long(d)) => {
                ints.add(
                    long(name, text, d)
                        .on_changed(move |v| put(s, SettingObject::Long(*v)))
                        .on_module_activated(move |w| {
                            open(w, value!(s, Long));
                        }),
                );
            }
            (SettingObject::String(_), SettingObject::String(d)) => {
                strings.add(
                    string(name, text, &d)
                        .on_changed(move |v| put(s, SettingObject::String(v.clone())))
                        .on_module_activated(move |w| {
                            open(w, value!(s, String));
                        }),
                );
            }
            (SettingObject::Color(c), _) => {
                // Java's default is the value the setting has now, and opening the tab sets this one again
                let now = SettingColor::rgba(c.get_red(), c.get_green(), c.get_blue(), c.get_alpha());
                colors.add(
                    color(name, text, now)
                        .on_changed(move |c| {
                            let [r, g, b, a] = [c.r, c.g, c.b, c.a].map(|v| v.clamp(0, 255) as u8);
                            put(s, SettingObject::Color(Color { r, g, b, a }));
                        })
                        .on_module_activated(move |w| {
                            w.set(now);
                        }),
                );
            }
            (SettingObject::List(_), d) => {
                let ty = s.get_type().get_type_name();
                let default = ids(Some(d));
                let default: Vec<&str> = default.iter().map(String::as_str).collect();
                if ty.ends_with(".Block>") {
                    block_lists.add(
                        list(ListOf::Block, name, text, &default)
                            .on_changed(move |v| put(s, SettingObject::List(v.iter().map(|id| SettingObject::Block(Block::of(id))).collect())))
                            .on_module_activated(move |w| {
                                open(w, Some(ids(s.value_object())));
                            }),
                    );
                } else if ty.ends_with(".Item>") {
                    item_lists.add(
                        list(ListOf::Item, name, text, &default)
                            .on_changed(move |v| put(s, SettingObject::List(v.iter().map(|id| SettingObject::Item(Item::of(id))).collect())))
                            .on_module_activated(move |w| {
                                open(w, Some(ids(s.value_object())));
                            }),
                    );
                }
            }
            _ => {}
        }
    }
    let found = "Baritone has this setting";
    Wrappers {
        settings,
        _apart: apart,
        walk_on_water: walk_on_water.expect(found),
        walk_on_lava: walk_on_lava.expect(found),
        step: step.expect(found),
        no_fall: no_fall.expect(found),
    }
}
