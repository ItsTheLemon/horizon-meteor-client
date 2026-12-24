//! `systems.modules.render.Fullbright`. Luminance is read by `native/sync.rs`, for the
//! light table of the blocks and the entities.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, int};
use mod_api::ClientHost;

crate::meteor_enum!(
    enum Mode { Gamma => "Gamma", Potion => "Potion", Luminance => "Luminance" }
);
crate::meteor_enum!(
    enum LightType { Sky => "SKY", Block => "BLOCK" }
);

struct Fullbright {
    /// The mode of the last tick, to notice a change of the setting while the module is on.
    last: Option<Mode>,
    mode: Setting<Mode>,
}

thread_local! {
    static LUMINANCE: std::cell::OnceCell<(Setting<Mode>, Setting<LightType>, Setting<i32>)> = const { std::cell::OnceCell::new() };
}

/// `getLuminance` of the sky and of blocks.
pub fn luminance() -> [u32; 2] {
    if !crate::modules::is_active("fullbright") {
        return [0, 0];
    }
    LUMINANCE.with(|l| match l.get() {
        Some((mode, kind, least)) if mode.get() == Mode::Luminance => {
            let least = least.get().clamp(0, 15) as u32;
            if kind.get() == LightType::Sky { [least, 0] } else { [0, least] }
        }
        _ => [0, 0],
    })
}

pub fn register() {
    crate::modules::add(Info::new(Category::Render, "fullbright", "Lights up your world!"), Fullbright::new);
}

impl Fullbright {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let mode = g.add(Mode::setting("mode", "The mode to use for Fullbright.", Mode::Gamma));
        let m = mode.clone();
        let kind = g.add(
            LightType::setting("light-type", "Which type of light to use for Luminance mode.", LightType::Block)
                .visible(move || m.get() == Mode::Luminance),
        );
        let m = mode.clone();
        let least = g.add(
            int("minimum-light-level", "Minimum light level when using Luminance mode.", 8)
                .visible(move || m.get() == Mode::Luminance)
                .range(0, 15)
                .slider_max(15),
        );
        LUMINANCE.with(|l| l.set((mode.clone(), kind, least)).ok());
        Fullbright { mode, last: None }
    }
}

impl Behaviour for Fullbright {
    fn on_deactivate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        self.last = None;
        crate::utils::want_fullbright(host, 2, false);
        if self.mode.get() == Mode::Potion {
            crate::interact::set_night_vision(false);
        }
    }

    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let mode = self.mode.get();
        // `onChanged`: any change to another mode ends night vision
        if self.last.replace(mode).is_some_and(|l| l != mode) && mode != Mode::Potion {
            crate::interact::set_night_vision(false);
        }
        crate::utils::want_fullbright(host, 2, mode == Mode::Gamma);
        if mode == Mode::Potion {
            crate::interact::set_night_vision(true);
        }
    }
}
