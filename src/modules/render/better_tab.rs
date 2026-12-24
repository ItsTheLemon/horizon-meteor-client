//! `systems.modules.render.BetterTab`, with `PlayerTabOverlayMixin` as the helpers in
//! `src/mixin/render/tab_*.rs`, which ask `hooks` below.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, SettingColor, Settings, boolean, color, int};
use mod_api::{ClientHost, DrawContext};
use std::cell::RefCell;

#[derive(Clone)]
struct Values {
    tab_size: Setting<i32>,
    tab_height: Setting<i32>,
    highlight_self: Setting<bool>,
    self_color: Setting<SettingColor>,
    friends: Setting<bool>,
    accurate_latency: Setting<bool>,
    gamemode: Setting<bool>,
}

thread_local! {
    static VALUES: RefCell<Option<Values>> = const { RefCell::new(None) };
    /// `mc.player`'s name.
    static ME: RefCell<String> = const { RefCell::new(String::new()) };
}

struct BetterTab {
    values: Values,
    /// This frame's latency texts: right edge, top and latency.
    latencies: Vec<(i32, i32, i32)>,
}

pub fn register() {
    crate::modules::add(Info::new(Category::Render, "better-tab", "Various improvements to the tab list."), BetterTab::new);
}

impl BetterTab {
    fn new(settings: &Settings) -> Self {
        let sg = settings.default_group();
        let tab_size =
            sg.add(int("tablist-size", "How many players in total to display in the tablist.", 100).min(1).slider(1, 1000));
        let tab_height = sg.add(int("column-height", "How many players to display in each column.", 20).min(1).slider(1, 1000));
        let highlight_self = sg.add(boolean("highlight-self", "Highlights yourself in the tablist.", true));
        let s = highlight_self.clone();
        let self_color = sg.add(
            color("self-color", "The color to highlight your name with.", crate::renderer::rgba(250, 130, 30, 255))
                .visible(move || s.get()),
        );
        let friends = sg.add(boolean("highlight-friends", "Highlights friends in the tablist.", true));
        let accurate_latency = sg.add(boolean("accurate-latency", "Shows latency as a number in the tablist.", true));
        let gamemode = sg.add(boolean("gamemode", "Display gamemode next to the nick.", false));
        let values = Values { tab_size, tab_height, highlight_self, self_color, friends, accurate_latency, gamemode };
        VALUES.set(Some(values.clone()));
        BetterTab { values, latencies: Vec::new() }
    }
}

impl Behaviour for BetterTab {
    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if let Some(name) = crate::utils::me(host).and_then(|e| e.name(host)) {
            ME.set(name);
        }
    }

    /// `modifyWidth`: 30 more pixels for the list, shared by its columns.
    fn tab_list_latency_width(&mut self, _: &Module, host: &dyn ClientHost, width: &mut i32) {
        if !self.values.accurate_latency.get() {
            return;
        }
        let listed = host.client_session().client_tab_list().map_or(1, |l| l.entries.len());
        let players = listed.clamp(1, self.values.tab_size.get().max(1) as usize) as i32;
        let height = self.values.tab_height.get().max(1);
        let (mut rows, mut cols) = (players, 1);
        while rows > height {
            cols += 1;
            rows = (players + cols - 1) / cols;
        }
        *width += 30 / cols;
    }

    /// `onExtractPingIcon`: the number is drawn in place of the icon.
    fn tab_list_latency_draw(&mut self, _: &Module, latency: i32, bounds: [i32; 4]) -> bool {
        if !self.values.accurate_latency.get() {
            return false;
        }
        self.latencies.push((bounds[2], bounds[1], latency));
        true
    }

    fn render_2d(&mut self, _: &Module, _: &dyn ClientHost, draw: &mut dyn DrawContext) {
        for (right, y, latency) in self.latencies.drain(..) {
            let latency = latency.clamp(0, 9999);
            let color = if latency < 150 {
                0xFF00_E970
            } else if latency < 300 {
                0xFFE7_D020
            } else {
                0xFFD7_4238
            };
            let text = format!("{latency}ms");
            let x = right as f32 - draw.text_width(&text);
            draw.text(&text, [x, y as f32], color, true);
        }
    }
}

/// What the tab list mixins ask. Every answer is vanilla's while the module is off.
pub mod hooks {
    use super::{ME, VALUES, Values};

    fn values() -> Option<Values> {
        if !crate::modules::get("better-tab").is_some_and(|m| m.is_active()) {
            return None;
        }
        VALUES.with_borrow(Clone::clone)
    }

    /// `column-height` and `tablist-size` for Horizon's own layout, 0 for its own numbers.
    pub fn layout() -> [u32; 2] {
        values().map_or([0, 0], |v| [v.tab_height.get().max(1) as u32, v.tab_size.get().max(1) as u32])
    }

    /// `tablist-size`.
    pub fn tab_size() -> Option<usize> {
        values().map(|v| v.tab_size.get().max(1) as usize)
    }

    pub struct Name {
        /// The highlight as 0xRRGGBB.
        pub color: Option<u32>,
        /// " [S]" and friends.
        pub suffix: Option<String>,
    }

    /// `getPlayerName`, or `None` to leave the game's own.
    pub fn name(player: &str, game_mode: i32) -> Option<Name> {
        let v = values()?;
        let rgb = |c: crate::settings::SettingColor| crate::renderer::argb(c) & 0x00FF_FFFF;
        let color = if v.highlight_self.get() && ME.with_borrow(|me| me == player) {
            Some(rgb(v.self_color.get()))
        } else if v.friends.get() && crate::systems::friends::is_friend(player) {
            Some(rgb(crate::systems::config::get().friend_color.get()))
        } else {
            None
        };
        let suffix = v.gamemode.get().then(|| {
            let mode = match game_mode {
                0 => "S",
                1 => "C",
                2 => "A",
                3 => "Sp",
                _ => "?",
            };
            format!(" [{mode}]")
        });
        Some(Name { color, suffix })
    }

    /// `ChatFormatting`'s colour codes, stripped from a highlighted name.
    pub fn strip_color_codes(name: &str) -> String {
        let mut out = String::with_capacity(name.len());
        let mut chars = name.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\u{a7}' && chars.peek().is_some_and(|n| n.is_ascii_hexdigit()) {
                chars.next();
                continue;
            }
            out.push(c);
        }
        out
    }
}
