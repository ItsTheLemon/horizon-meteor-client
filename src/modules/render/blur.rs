//! `systems.modules.render.Blur`. The passes are in `mixin/render/hand_drawn.rs` (after the world and the
//! hand); this decides each frame how strong they are.
use crate::module::{Behaviour, Category, Info};
use crate::settings::{Setting, Settings, boolean, int};
use mod_api::ClientHost;
use std::cell::OnceCell;
use std::sync::{Mutex, PoisonError};

/// Levels and offsets per strength, as in Java (from picom).
const STRENGTHS: [(usize, f32); 20] = [
    (1, 1.25),
    (1, 2.25),
    (2, 2.0),
    (2, 3.0),
    (2, 4.25),
    (3, 2.5),
    (3, 3.25),
    (3, 4.25),
    (3, 5.5),
    (4, 3.25),
    (4, 4.0),
    (4, 5.0),
    (4, 6.0),
    (4, 7.25),
    (4, 8.25),
    (5, 4.5),
    (5, 5.25),
    (5, 6.25),
    (5, 7.25),
    (5, 8.5),
];

#[derive(Clone)]
struct Options {
    strength: Setting<i32>,
    fade_time: Setting<i32>,
    meteor: Setting<bool>,
    inventories: Setting<bool>,
    chat: Setting<bool>,
    other: Setting<bool>,
}

thread_local! {
    static OPTIONS: OnceCell<Options> = const { OnceCell::new() };
}

/// What the renderer needs, kept apart from the settings: it may ask from another thread.
struct Fade {
    should_render: bool,
    strength: i32,
    fade_time: i64,
    enabled: bool,
    fade_end_at: i64,
}

static FADE: Mutex<Fade> =
    Mutex::new(Fade { should_render: false, strength: 5, fade_time: 100, enabled: false, fade_end_at: -1 });

struct Blur;

pub fn register() {
    crate::modules::add(Info::new(Category::Render, "blur", "Blurs background when in GUI screens."), |settings: &Settings| {
        let g = settings.default_group();
        let screens = settings.group("Screens");
        let options = Options {
            strength: g.add(int("strength", "How strong the blur should be.", 5).range(1, 20).slider(1, 20)),
            fade_time: g.add(int("fade-time", "How long the fade will last in milliseconds.", 100).min(0).slider_max(500)),
            meteor: screens.add(boolean("meteor", "Applies blur to Meteor screens.", true)),
            inventories: screens.add(boolean("inventories", "Applies blur to inventory screens.", true)),
            chat: screens.add(boolean("chat", "Applies blur when in chat.", false)),
            other: screens.add(boolean("other", "Applies blur to all other screen types.", true)),
        };
        OPTIONS.with(|o| o.set(options).ok());
        Blur
    });
}

impl Behaviour for Blur {}

fn should_render(host: &dyn ClientHost, o: &Options) -> bool {
    if !crate::modules::is_active("blur") {
        return false;
    }
    if crate::gui::is_open(host) {
        return o.meteor.get();
    }
    let Some(screen) = host.current_screen() else { return false };
    let id = screen.id.to_string();
    let id = id.strip_prefix("minecraft:").unwrap_or(&id);
    // a lectern has a menu but its screen is a book
    let container = match &screen.menu {
        Some(menu) => !menu.to_string().ends_with("lectern"),
        None => matches!(id, "inventory" | "creative"),
    };
    if container {
        o.inventories.get()
    } else if id == "chat" {
        o.chat.get()
    } else {
        o.other.get()
    }
}

/// Every frame, with the module off too: it fades out.
pub fn frame(host: &dyn ClientHost) {
    let Some(o) = OPTIONS.with(|o| o.get().cloned()) else { return };
    let should = should_render(host, &o);
    let mut f = FADE.lock().unwrap_or_else(PoisonError::into_inner);
    f.should_render = should;
    f.strength = o.strength.get();
    f.fade_time = i64::from(o.fade_time.get());
}

/// `onRenderAfterWorld`: the levels and the offset of this frame's blur, or none.
pub fn levels() -> Option<(usize, f32)> {
    let mut f = FADE.lock().unwrap_or_else(PoisonError::into_inner);
    let time = crate::utils::millis();
    f.step(time)
}

impl Fade {
    fn step(&mut self, time: i64) -> Option<(usize, f32)> {
        if self.enabled {
            if !self.should_render {
                if self.fade_end_at == -1 {
                    self.fade_end_at = time + self.fade_time;
                }
                if time >= self.fade_end_at {
                    self.enabled = false;
                    self.fade_end_at = -1;
                }
            }
        } else if self.should_render {
            self.enabled = true;
            self.fade_end_at = time + self.fade_time;
        }
        if !self.enabled {
            return None;
        }
        let mut progress = 1.0;
        if time < self.fade_end_at {
            let left = (self.fade_end_at - time) as f64 / self.fade_time as f64;
            progress = if self.should_render { 1.0 - left } else { left };
        } else {
            self.fade_end_at = -1;
        }
        let index = (f64::from(self.strength - 1) * progress) as usize;
        Some(STRENGTHS[index.min(STRENGTHS.len() - 1)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fades_in_and_out() {
        let mut f = Fade { should_render: true, strength: 20, fade_time: 100, enabled: false, fade_end_at: -1 };
        assert_eq!(f.step(1000), Some((1, 1.25)));
        assert_eq!(f.step(1050), Some(STRENGTHS[9]));
        assert_eq!(f.step(1100), Some((5, 8.5)));
        f.should_render = false;
        assert_eq!(f.step(2000), Some((5, 8.5)));
        assert_eq!(f.step(2050), Some(STRENGTHS[9]));
        assert_eq!(f.step(2100), None);
        assert_eq!(f.step(2200), None);
    }
}
