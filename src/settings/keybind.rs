//! `utils.misc.Keybind`. Keys are kept as their vanilla names (`key.keyboard.r`, `key.mouse.4`).
use crate::nbt::{Compound, Tag};

pub const UNKNOWN: &str = "key.keyboard.unknown";
/// `Modifier` names in declaration order (which is also how they are saved), with the bit each has
/// in Horizon's input events (the GLFW encoding).
const MODIFIERS: [(&str, u32); 4] = [("SHIFT", 1), ("CONTROL", 2), ("ALT", 4), ("SUPER", 8)];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keybind {
    pub key: String,
    /// Bit i = `MODIFIERS[i]` is part of the bind.
    mods: u8,
}

impl Default for Keybind {
    fn default() -> Self {
        Keybind { key: UNKNOWN.to_owned(), mods: 0 }
    }
}

/// The modifier bits a raw input-event modifier mask holds.
pub fn modifier_bits(raw: u32) -> u8 {
    MODIFIERS.iter().enumerate().filter(|(_, (_, m))| raw & m != 0).fold(0, |a, (i, _)| a | 1 << i)
}

impl Keybind {
    pub fn none() -> Self {
        Self::default()
    }
    pub fn key(name: &str) -> Self {
        Keybind { key: name.to_owned(), mods: 0 }
    }
    /// `fromKey(int)`: an SDL scancode.
    pub fn from_code(code: i32) -> Self {
        const NAMED: [(i32, &str); 58] = [
            (39, "0"), (40, "enter"), (41, "escape"), (42, "backspace"), (43, "tab"), (44, "space"), (45, "minus"), (46, "equal"),
            (47, "left.bracket"), (48, "right.bracket"), (49, "backslash"), (51, "semicolon"), (52, "apostrophe"), (53, "grave.accent"),
            (54, "comma"), (55, "period"), (56, "slash"), (57, "caps.lock"), (70, "print.screen"), (71, "scroll.lock"), (72, "pause"),
            (73, "insert"), (74, "home"), (75, "page.up"), (76, "delete"), (77, "end"), (78, "page.down"), (79, "right"), (80, "left"),
            (81, "down"), (82, "up"), (83, "num.lock"), (84, "keypad.divide"), (85, "keypad.multiply"), (86, "keypad.subtract"),
            (87, "keypad.add"), (88, "keypad.enter"), (98, "keypad.0"), (99, "keypad.decimal"), (100, "world.1"), (101, "menu"),
            (103, "keypad.equal"), (224, "left.control"), (225, "left.shift"), (226, "left.alt"), (227, "left.win"),
            (228, "right.control"), (229, "right.shift"), (230, "right.alt"), (231, "right.win"),
            (89, "keypad.1"), (90, "keypad.2"), (91, "keypad.3"), (92, "keypad.4"), (93, "keypad.5"), (94, "keypad.6"),
            (95, "keypad.7"), (96, "keypad.8"),
        ];
        let name = match code {
            0 => return Self::none(),
            4..=29 => char::from(b'a' + (code - 4) as u8).to_string(),
            30..=38 => (code - 29).to_string(),
            58..=69 => format!("f{}", code - 57),
            97 => "keypad.9".to_owned(),
            104..=115 => format!("f{}", code - 91),
            _ => NAMED.iter().find(|(c, _)| *c == code).map_or_else(|| code.to_string(), |(_, n)| (*n).to_owned()),
        };
        Self::key(&format!("key.keyboard.{name}"))
    }
    pub fn is_set(&self) -> bool {
        self.key != UNKNOWN
    }
    /// `isPressed()`: held right now, with its modifiers.
    pub fn is_pressed(&self) -> bool {
        const KEYS: [&str; 4] = ["shift", "control", "alt", "win"];
        let down = crate::utils::key_down;
        let held = |i: usize| ["left", "right"].iter().any(|s| down(&format!("key.keyboard.{s}.{}", KEYS[i])));
        self.is_set() && (!self.is_key() || (0..4).all(|i| self.mods & 1 << i == 0 || held(i))) && down(&self.key)
    }
    pub fn is_key(&self) -> bool {
        !self.key.starts_with("key.mouse.")
    }
    pub fn has_mods(&self) -> bool {
        self.mods != 0
    }
    pub fn set(&mut self, key: &str, raw_modifiers: u32) {
        self.key = key.to_owned();
        self.mods = if self.is_key() { modifier_bits(raw_modifiers) } else { 0 };
    }
    /// `canBindTo`: never Escape, never the left or right mouse button, never a modifier with modifiers.
    pub fn can_bind_to(key: &str, raw_modifiers: u32) -> bool {
        if key.starts_with("key.mouse.") {
            return key != "key.mouse.left" && key != "key.mouse.right";
        }
        let is_mod = ["control", "shift", "alt", "win"].iter().any(|m| key.ends_with(&format!(".{m}")));
        if modifier_bits(raw_modifiers) != 0 && is_mod {
            return false;
        }
        key != UNKNOWN && key != "key.keyboard.escape"
    }
    /// `matches(key, modifiers)`: a bind without modifiers ignores what is held.
    pub fn matches(&self, key: &str, raw_modifiers: u32) -> bool {
        self.is_set() && self.key == key && (self.mods == 0 || self.mods == modifier_bits(raw_modifiers))
    }
    pub fn to_tag(&self) -> Compound {
        let mut t = Compound::new();
        t.put_str("key", self.key.clone());
        let list = MODIFIERS.iter().enumerate().filter(|(i, _)| self.mods & (1 << i) != 0).map(|(_, (n, _))| Tag::str(*n));
        t.put("modifiers", Tag::list(list.collect()));
        t
    }
    pub fn from_tag(&mut self, t: &Compound) {
        if !t.contains("key") {
            // the form before 26.3: GLFW's numbers
            let (Some(Tag::Byte(is_key)), Some(Tag::Int(value))) = (t.get("isKey"), t.get("value")) else { return };
            if *is_key != 0 {
                self.set(&legacy_key(*value), t.int_or("modifiers", 0) as u32);
            } else if *value != 0 {
                self.set(&legacy_mouse(*value), 0);
            }
            return;
        }
        self.key = t.str_or("key", UNKNOWN).to_owned();
        self.mods = t.strings("modifiers").iter().fold(0, |a, s| {
            MODIFIERS.iter().position(|(n, _)| n == s).map_or(a, |i| a | 1 << i)
        });
    }
}

/// `LegacyMappings.KEY`
fn legacy_key(glfw: i32) -> String {
    const NAMED: [(i32, &str); 49] = [
        (32, "space"),
        (39, "apostrophe"),
        (44, "comma"),
        (45, "minus"),
        (46, "period"),
        (47, "slash"),
        (59, "semicolon"),
        (61, "equal"),
        (91, "left.bracket"),
        (92, "backslash"),
        (93, "right.bracket"),
        (96, "grave.accent"),
        (161, "world.1"),
        (162, "world.2"),
        (256, "escape"),
        (257, "enter"),
        (258, "tab"),
        (259, "backspace"),
        (260, "insert"),
        (261, "delete"),
        (262, "right"),
        (263, "left"),
        (264, "down"),
        (265, "up"),
        (266, "page.up"),
        (267, "page.down"),
        (268, "home"),
        (269, "end"),
        (280, "caps.lock"),
        (281, "scroll.lock"),
        (282, "num.lock"),
        (283, "print.screen"),
        (284, "pause"),
        (330, "keypad.period"),
        (331, "keypad.divide"),
        (332, "keypad.multiply"),
        (333, "keypad.subtract"),
        (334, "keypad.add"),
        (335, "keypad.enter"),
        (336, "keypad.equal"),
        (340, "left.shift"),
        (341, "left.control"),
        (342, "left.alt"),
        (343, "left.win"),
        (344, "right.shift"),
        (345, "right.control"),
        (346, "right.alt"),
        (347, "right.win"),
        (348, "menu"),
    ];
    let name = match glfw {
        48..=57 | 65..=90 => (glfw as u8 as char).to_ascii_lowercase().to_string(),
        290..=313 => format!("f{}", glfw - 289),
        320..=329 => format!("keypad.{}", glfw - 320),
        _ => match NAMED.iter().find(|n| n.0 == glfw) {
            Some((_, name)) => (*name).to_owned(),
            None => return UNKNOWN.to_owned(),
        },
    };
    format!("key.keyboard.{name}")
}

/// `LegacyMappings.translateMouse`
fn legacy_mouse(glfw: i32) -> String {
    match glfw {
        1 => "key.mouse.right".to_owned(),
        2 => "key.mouse.middle".to_owned(),
        n => format!("key.mouse.{}", n + 1),
    }
}

impl std::fmt::Display for Keybind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if !self.is_set() {
            return f.write_str("None");
        }
        for (i, name) in [(1u8, "Ctrl + "), (3, "Cmd + "), (2, "Alt + "), (0, "Shift + ")] {
            if self.mods & (1 << i) != 0 {
                f.write_str(name)?;
            }
        }
        f.write_str(&display_name(&self.key))
    }
}

thread_local! {
    /// The names the game gives keys: a letter's follows the keyboard layout.
    static NAMES: std::cell::RefCell<std::collections::HashMap<String, String>> = std::cell::RefCell::default();
}

/// `Key.getDisplayName().getString()`.
pub fn display_name(key: &str) -> String {
    NAMES.with_borrow(|n| n.get(key).cloned()).unwrap_or_else(|| key.to_owned())
}

/// Asks the game for the name of every key: a `Keybind` has no way to ask when it is shown.
pub fn read_names(host: &dyn mod_api::ClientHost) {
    let named = "unknown escape enter tab backspace space minus equal left.bracket right.bracket backslash semicolon \
        apostrophe grave.accent comma period slash caps.lock world.1 world.2 print.screen scroll.lock pause insert \
        home page.up delete end page.down right left down up num.lock menu left.shift right.shift left.control \
        right.control left.alt right.alt left.win right.win keypad.add keypad.subtract keypad.multiply \
        keypad.divide keypad.decimal keypad.enter keypad.equal";
    let mut keys: Vec<String> = named.split_whitespace().map(|k| format!("key.keyboard.{k}")).collect();
    keys.extend(('a'..='z').chain('0'..='9').map(|c| format!("key.keyboard.{c}")));
    keys.extend((1..=25).map(|n| format!("key.keyboard.f{n}")));
    keys.extend((0..=9).map(|n| format!("key.keyboard.keypad.{n}")));
    keys.extend(["left", "right", "middle"].map(|b| format!("key.mouse.{b}")));
    keys.extend((4..=16).map(|n| format!("key.mouse.{n}")));
    let name = |key: String| {
        let shown = host.text_string(&mod_api::Text::new(mod_api::text::TextContent::Keybind(key.clone()))).ok()?;
        Some((key, shown))
    };
    NAMES.set(keys.into_iter().filter_map(name).collect());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_old_form() {
        let read = |is_key: i8, value: i32, modifiers: i32| {
            let mut t = Compound::new();
            t.put("isKey", Tag::Byte(is_key));
            t.put("value", Tag::Int(value));
            t.put("modifiers", Tag::Int(modifiers));
            let mut k = Keybind::none();
            k.from_tag(&t);
            (k.key.clone(), k.mods)
        };
        assert_eq!(read(1, 82, 0), ("key.keyboard.r".to_owned(), 0));
        assert_eq!(read(1, 301, 2), ("key.keyboard.f12".to_owned(), 2));
        assert_eq!(read(1, 344, 0), ("key.keyboard.right.shift".to_owned(), 0));
        assert_eq!(read(1, -1, 0), (UNKNOWN.to_owned(), 0));
        assert_eq!(read(0, 3, 0), ("key.mouse.4".to_owned(), 0));
        assert_eq!(read(0, 0, 0), (UNKNOWN.to_owned(), 0));
    }
}
