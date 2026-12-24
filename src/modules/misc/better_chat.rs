//! `systems.modules.misc.BetterChat`. The chat itself is the game's: src/mixin/misc/chat_*.rs ask
//! here what to do with a message, its lines and the box it is typed in.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, int, string, strings};
use fancy_regex::Regex;
use mod_api::text::TextStyle;
use mod_api::{ClientHost, Text};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone)]
struct Values {
    annoy: Setting<bool>,
    fancy: Setting<bool>,
    timestamps: Setting<bool>,
    show_seconds: Setting<bool>,
    player_heads: Setting<bool>,
    coords_protection: Setting<bool>,
    keep_history: Setting<bool>,
    anti_spam: Setting<bool>,
    anti_spam_depth: Setting<i32>,
    anti_clear: Setting<bool>,
    filter_regex: Setting<bool>,
    regex_filters: Setting<Vec<String>>,
    infinite_chat_box: Setting<bool>,
    longer_chat_history: Setting<bool>,
    longer_chat_lines: Setting<i32>,
    prefix: Setting<bool>,
    prefix_random: Setting<bool>,
    prefix_text: Setting<String>,
    prefix_small_caps: Setting<bool>,
    suffix: Setting<bool>,
    suffix_random: Setting<bool>,
    suffix_text: Setting<String>,
    suffix_small_caps: Setting<bool>,
}

struct BetterChat(Values);

struct Patterns {
    anti_spam: Regex,
    anti_clear: Regex,
    timestamp: Regex,
    username: Regex,
    head_timestamp: Regex,
    coords: Regex,
}

thread_local! {
    static STATE: RefCell<Option<(Rc<Module>, Values)>> = RefCell::default();
    static PATTERNS: Patterns = {
        let regex = |s: &str| Regex::new(s).expect("a fixed pattern");
        Patterns {
            anti_spam: regex(r" \(([0-9]{1,9})\)$"),
            anti_clear: regex(r"\n(\n|[ \t\n\x0B\f\r])+\n"),
            timestamp: regex(r"^(<[0-9]{2}:[0-9]{2}(?::[0-9]{2})?> )"),
            username: regex(r"^(?:<[0-9]{2}:[0-9]{2}>[ \t\n\x0B\f\r])?<(.*?)>.*$"),
            head_timestamp: regex(r"^<[0-9]{1,2}:[0-9]{1,2}>"),
            coords: regex(
                r"(-?[0-9]{3,}(?:\.[0-9]*)?)(?:[ \t\n\x0B\f\r]+(-?[0-9]{1,3}(?:\.[0-9]*)?))?[ \t\n\x0B\f\r]+(-?[0-9]{3,}(?:\.[0-9]*)?)",
            ),
        }
    };
    /// `filterRegexList`, and the setting's list it was made of.
    static FILTERS: RefCell<(Vec<Regex>, Vec<String>)> = RefCell::default();
    /// The game's own chat capacity while the longer chat history stands in for it.
    static CAPACITY: Cell<Option<(usize, Option<usize>)>> = const { Cell::new(None) };
    /// `ChatListener`'s sender: of the message told last, and of the one being added.
    static TOLD: Cell<u128> = const { Cell::new(0) };
    static ADDING: Cell<u128> = const { Cell::new(0) };
    /// The sender of each message's lines, by the address of the text they share.
    static SENDERS: RefCell<std::collections::HashMap<usize, u128>> = RefCell::default();
    static PLAYERS: RefCell<Vec<(String, u128)>> = RefCell::default();
}

const NAME: &str = "better-chat";

pub fn register() {
    crate::modules::add(
        Info::new(Category::Misc, "better-chat", "Improves your chat experience in various ways."),
        |s| {
            let values = Values::new(s);
            STATE.set(None);
            VALUES.set(Some(values.clone()));
            BetterChat(values)
        },
    );
}

thread_local! {
    static VALUES: RefCell<Option<Values>> = RefCell::default();
}

/// `f` with the settings, while the module is active.
fn active<R>(f: impl FnOnce(&Values) -> R) -> Option<R> {
    if STATE.with_borrow(Option::is_none) {
        let (module, values) = (crate::modules::get(NAME)?, VALUES.with_borrow(Clone::clone)?);
        STATE.set(Some((module, values)));
    }
    STATE.with_borrow(|s| s.as_ref().filter(|(m, _)| m.is_active()).map(|(_, v)| f(v)))
}

impl Values {
    fn new(settings: &Settings) -> Self {
        let general = settings.default_group();
        let filter = settings.group("Filter");
        let longer = settings.group("Longer Chat");
        let pre = settings.group("Prefix");
        let suf = settings.group("Suffix");
        let on = |s: &Setting<bool>| {
            let s = s.clone();
            move || s.get()
        };
        let off = |s: &Setting<bool>| {
            let s = s.clone();
            move || !s.get()
        };
        let annoy = general.add(boolean("annoy", "Makes your messages aNnOyInG.", false));
        let fancy = general.add(boolean("fancy-chat", "Makes your messages ғᴀɴᴄʏ!", false));
        let timestamps =
            general.add(boolean("timestamps", "Adds client-side time stamps to the beginning of chat messages.", false));
        let show_seconds = general
            .add(boolean("show-seconds", "Shows seconds in the chat message timestamps", false).visible(on(&timestamps)));
        let player_heads = general.add(boolean("player-heads", "Displays player heads next to their messages.", true));
        let coords_protection = general.add(boolean(
            "coords-protection",
            "Prevents you from sending messages in chat that may contain coordinates.",
            true,
        ));
        let keep_history = general.add(boolean(
            "keep-history",
            "Prevents the chat history from being cleared when disconnecting.",
            true,
        ));

        let anti_spam = filter.add(boolean("anti-spam", "Blocks duplicate messages from filling your chat.", true));
        let anti_spam_depth = filter
            .add(int("depth", "How many messages to filter.", 20).min(1).slider_min(1).visible(on(&anti_spam)));
        let anti_clear = filter.add(boolean("anti-clear", "Prevents servers from clearing chat.", true));
        let filter_regex =
            filter.add(boolean("filter-regex", "Filter out chat messages that match the regex filter.", false));
        let regex_filters = filter
            .add(strings("regex-filter", "Regex filter used for filtering chat messages.", &[]).visible(on(&filter_regex)));

        let infinite_chat_box =
            longer.add(boolean("infinite-chat-box", "Lets you type infinitely long messages.", true));
        let longer_chat_history = longer.add(boolean("longer-chat-history", "Extends chat length.", true));
        let longer_chat_lines = longer.add(
            int("extra-lines", "The amount of extra chat lines.", 1000)
                .min(0)
                .slider(0, 1000)
                .visible(on(&longer_chat_history)),
        );

        let prefix = pre.add(boolean("prefix", "Adds a prefix to your chat messages.", false));
        let prefix_random = pre.add(boolean("random", "Uses a random number as your prefix.", false));
        let prefix_text = pre.add(string("text", "The text to add as your prefix.", "> ").visible(off(&prefix_random)));
        let prefix_small_caps =
            pre.add(boolean("small-caps", "Uses small caps in the prefix.", false).visible(off(&prefix_random)));

        let suffix = suf.add(boolean("suffix", "Adds a suffix to your chat messages.", false));
        let suffix_random = suf.add(boolean("random", "Uses a random number as your suffix.", false));
        let suffix_text = suf.add(
            string("text", "The text to add as your suffix.", " | meteor on crack!").visible(off(&suffix_random)),
        );
        let suffix_small_caps =
            suf.add(boolean("small-caps", "Uses small caps in the suffix.", true).visible(off(&suffix_random)));
        Values {
            annoy,
            fancy,
            timestamps,
            show_seconds,
            player_heads,
            coords_protection,
            keep_history,
            anti_spam,
            anti_spam_depth,
            anti_clear,
            filter_regex,
            regex_filters,
            infinite_chat_box,
            longer_chat_history,
            longer_chat_lines,
            prefix,
            prefix_random,
            prefix_text,
            prefix_small_caps,
            suffix,
            suffix_random,
            suffix_text,
            suffix_small_caps,
        }
    }

    fn affix(text: &str, small_caps: bool, random: bool) -> String {
        if random {
            format!("({:03}) ", crate::utils::random_int(0, 1000))
        } else if small_caps {
            apply_fancy(text)
        } else {
            text.to_owned()
        }
    }
    fn prefix(&self) -> String {
        if !self.prefix.get() {
            return String::new();
        }
        Self::affix(&self.prefix_text.get(), self.prefix_small_caps.get(), self.prefix_random.get())
    }
    fn suffix(&self) -> String {
        if !self.suffix.get() {
            return String::new();
        }
        Self::affix(&self.suffix_text.get(), self.suffix_small_caps.get(), self.suffix_random.get())
    }
}

/// Each tick, active or not: the filter list's patterns (`compileFilterRegexList`), and who is online.
pub fn tick(host: &mut dyn ClientHost) {
    let Some(values) = VALUES.with_borrow(Clone::clone) else { return };
    let list = values.regex_filters.get();
    if FILTERS.with_borrow(|(_, from)| *from != list) {
        let (mut list, mut patterns, mut i) = (list, Vec::new(), 0);
        while i < list.len() {
            match Regex::new(&list[i]) {
                Ok(p) => patterns.push(p),
                Err(_) => {
                    let removed = list.remove(i);
                    values.regex_filters.set(list.clone());
                    if let Some(module) = crate::modules::get(NAME) {
                        module.error(host, &format!("Removing Invalid regex: {removed}"));
                    }
                }
            }
            i += 1;
        }
        FILTERS.set((patterns, list));
    }
    if active(|v| v.player_heads.get()) == Some(true) {
        let list = host.client_session().client_tab_list();
        PLAYERS.set(list.map_or_else(Vec::new, |l| l.entries.into_iter().map(|e| (e.name, e.uuid)).collect()));
    }
}

// ---------------------------------------------------------------- receiving

/// What `onMessageReceive` does to a message.
pub struct Received {
    pub cancel: bool,
    pub anti_clear: bool,
    /// How many messages to look for the same text in.
    pub depth: Option<usize>,
    /// `<HH:mm> `
    pub timestamp: Option<String>,
}

pub fn receive(message: &str) -> Option<Received> {
    active(|v| {
        let found = |p: &Regex| p.is_match(message).unwrap_or(false);
        Received {
            cancel: v.filter_regex.get() && FILTERS.with_borrow(|(patterns, _)| patterns.iter().any(found)),
            anti_clear: v.anti_clear.get() && PATTERNS.with(|p| found(&p.anti_clear)),
            depth: v.anti_spam.get().then(|| v.anti_spam_depth.get() as usize),
            timestamp: v.timestamps.get().then(|| format!("<{}> ", crate::json::local_clock(v.show_seconds.get()))),
        }
    })
}

/// A part of a cleared message, without its run of empty lines.
pub fn unclear(part: &str) -> Option<String> {
    PATTERNS.with(|p| match p.anti_clear.replace_all(part, "\n\n") {
        std::borrow::Cow::Owned(s) => Some(s),
        std::borrow::Cow::Borrowed(_) => None,
    })
}

/// `appendAntiSpam`: the count to show when `earlier` says the same as `message`.
pub fn repeated(message: &str, earlier: &str) -> Option<i64> {
    PATTERNS.with(|p| {
        let earlier = match p.timestamp.find(earlier) {
            Ok(Some(m)) => &earlier[m.end()..],
            _ => earlier,
        };
        if message == earlier {
            return Some(2);
        }
        let found = p.anti_spam.captures(earlier).ok()??;
        let number: i64 = found.get(1)?.as_str().parse().ok()?;
        (&earlier[..found.get(0)?.start()] == message).then_some(number + 1)
    })
}

// ---------------------------------------------------------------- the chat's size and lines

/// The chat's capacity: what it has now, what it should have. None: as it is.
pub fn capacity(now: Option<usize>) -> Option<Option<usize>> {
    let ours = CAPACITY.get().filter(|(ours, _)| now == Some(*ours));
    let own = ours.map_or(now, |(_, own)| own);
    let extra = active(|v| v.longer_chat_history.get().then(|| v.longer_chat_lines.get() as usize)).flatten();
    let want = match extra {
        Some(extra) => {
            let size = own.unwrap_or(100) + extra;
            CAPACITY.set(Some((size, own)));
            Some(size)
        }
        None => {
            CAPACITY.set(None);
            own
        }
    };
    (want != now).then_some(want)
}
/// The own capacity, for the sent messages, which don't get longer.
pub fn own_capacity(now: Option<usize>) -> Option<usize> {
    match CAPACITY.get() {
        Some((ours, own)) if now == Some(ours) => {
            CAPACITY.set(None);
            own
        }
        _ => now,
    }
}

/// `ChatListener.showMessageToPlayer`: whose message comes next, 0 for none.
pub fn told(sender: u128) {
    TOLD.set(sender);
}
pub fn adding(player_message: bool) {
    let told = TOLD.replace(0);
    ADDING.set(if player_message { told } else { 0 });
}
pub fn added() {
    ADDING.set(0);
}
/// A message's lines were made; `text` is the address of the text they share.
pub fn lines_added(text: usize) {
    SENDERS.with_borrow_mut(|s| match ADDING.get() {
        0 => {
            s.remove(&text);
        }
        sender => {
            s.insert(text, sender);
        }
    });
}

pub fn keep_history() -> bool {
    active(|v| v.keep_history.get()).unwrap_or(false)
}
pub fn infinite_chat_box() -> bool {
    active(|v| v.infinite_chat_box.get()).unwrap_or(false)
}

/// `StringUtil.trimChatMessage(StringUtils.normalizeSpace(message.trim()))` without the cut.
pub fn normalized(message: &str) -> String {
    let space = |c: char| {
        matches!(c, '\t'..='\r' | '\u{1c}'..='\u{1f}' | ' ' | '\u{1680}' | '\u{2000}'..='\u{2006}' | '\u{2008}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{205f}' | '\u{3000}')
    };
    message.trim_matches(|c: char| c <= ' ').split(space).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

// ---------------------------------------------------------------- player heads

/// `modifyChatWidth`: the room for the heads.
pub fn head_room() -> i32 {
    if active(|v| v.player_heads.get()) == Some(true) { 10 } else { 0 }
}

#[derive(Clone, Copy)]
pub enum Head {
    Texture(&'static str),
    Player(u128),
}

thread_local! {
    static FACES: RefCell<Vec<PlayerFace>> = const { RefCell::new(Vec::new()) };
    static CANVAS: Cell<Option<*mut ()>> = const { Cell::new(None) };
}

/// What the chat is to be drawn on, from `mixin/misc/chat_draw.rs` to `chat_recent.rs`.
pub fn set_canvas(canvas: *mut ()) {
    CANVAS.set(Some(canvas));
}
pub fn take_canvas() -> Option<*mut ()> {
    CANVAS.take()
}

/// A player's head to draw once the chat is.
pub struct PlayerFace {
    pub uuid: u128,
    /// The row's y in the chat, which is drawn at `offset`, scaled, then moved right by `left`.
    pub y: i32,
    pub offset: [f32; 2],
    pub scale: f32,
    pub left: f32,
    pub color: u32,
}

pub fn face(face: PlayerFace) {
    FACES.with_borrow_mut(|f| f.push(face));
}
pub fn take_faces() -> Vec<PlayerFace> {
    FACES.take()
}

/// The head at a message's first line. `lines_text` is the address of the text its lines share.
pub fn head(line: &str, lines_text: usize) -> Option<Head> {
    let text = line.trim_matches(|c: char| c <= ' ');
    let start = PATTERNS.with(|p| p.head_timestamp.find(text).ok().flatten().map_or(0, |m| m.end() + 1));
    if let Some(rest) = text.get(start..) {
        for (prefix, texture) in [
            ("[Meteor]", "meteor_client:textures/icons/chat/meteor.png"),
            ("[Baritone]", "meteor_client:textures/icons/chat/baritone.png"),
        ] {
            if rest.starts_with(prefix) {
                return Some(Head::Texture(texture));
            }
        }
    }
    PLAYERS.with_borrow(|online| {
        let sender = SENDERS.with_borrow(|s| s.get(&lines_text).copied()).or_else(|| {
            let found = PATTERNS.with(|p| p.username.captures(text).ok().flatten())?;
            let name = found.get(1)?.as_str().to_owned();
            online.iter().find(|(n, _)| *n == name).map(|(_, id)| *id)
        })?;
        online.iter().any(|(_, id)| *id == sender).then_some(Head::Player(sender))
    })
}

// ---------------------------------------------------------------- sending

fn apply_annoy(message: &str) -> String {
    let one = |mut it: std::char::ToUppercase, c| if it.len() == 1 { it.next().unwrap_or(c) } else { c };
    let low = |c: char| if c == 'İ' { 'i' } else { c.to_lowercase().next().unwrap_or(c) };
    message.chars().enumerate().map(|(i, c)| if i % 2 == 0 { one(c.to_uppercase(), c) } else { low(c) }).collect()
}

fn apply_fancy(message: &str) -> String {
    const SMALL_CAPS: &str = "ᴀʙᴄᴅᴇꜰɢʜɪᴊᴋʟᴍɴᴏᴩqʀꜱᴛᴜᴠᴡxyᴢ";
    message
        .chars()
        .map(|c| if c.is_ascii_lowercase() { SMALL_CAPS.chars().nth((c as u8 - b'a') as usize).unwrap_or(c) } else { c })
        .collect()
}

fn contains_coordinates(message: &str) -> bool {
    PATTERNS.with(|p| p.coords.is_match(message).unwrap_or(false))
}

fn send_button(message: &str) -> Text {
    let mut gray = TextStyle::default();
    gray.color = Some("gray".to_owned());
    let hint = Text::literal("")
        .append(
            Text::literal("Send your message to the global chat even if there are coordinates:").with_style(gray),
        )
        .append(Text::literal(format!("\n{message}")));
    let mut style = TextStyle::default();
    style.color = Some("dark_red".to_owned());
    style.click = Some(crate::chat::command_click(&format!("{}say {message}", crate::systems::config::get().prefix.get())));
    style.hover = crate::commands::systems::hover(hint);
    Text::literal("[SEND ANYWAY]").with_style(style)
}

impl Behaviour for BetterChat {
    fn send_message(&mut self, _: &Module, host: &mut dyn ClientHost, message: &mut String, cancel: &mut bool) {
        let v = &self.0;
        let mut text = message.clone();
        if v.annoy.get() {
            text = apply_annoy(&text);
        }
        if v.fancy.get() {
            text = apply_fancy(&text);
        }
        text = v.prefix() + &text + &v.suffix();
        if v.coords_protection.get() && contains_coordinates(&text) {
            let warning =
                Text::literal("It looks like there are coordinates in your message! ").append(send_button(&text));
            crate::chat::send_text(host, "", None, warning);
            *cancel = true;
            return;
        }
        *message = text;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn texts() {
        assert_eq!(apply_annoy("hello"), "HeLlO");
        assert_eq!(apply_fancy("abcA"), "ᴀʙᴄA");
        assert!(contains_coordinates("at 100 64 -200") && contains_coordinates("1234 5678") && !contains_coordinates("10 20 30"));
        assert_eq!(repeated("hi", "hi"), Some(2));
        assert_eq!(repeated("hi", "<12:30> hi (7)"), Some(8));
        assert_eq!(repeated("hi", "hi there (7)"), None);
        assert_eq!(unclear("a\n\n\n \nb").as_deref(), Some("a\n\nb"));
        assert_eq!(unclear("a\n\nb"), None);
        assert_eq!(normalized("  a \t b\u{a0}c "), "a b\u{a0}c");
    }
}
