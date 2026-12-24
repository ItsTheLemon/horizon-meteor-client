//! `systems.modules.player.AutoFish`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, int};
use crate::{game, inv, tick_rate, utils};
use mod_api::{ClientHost, ItemStack};
use std::cell::Cell;

thread_local! {
    /// `fishing.getHookedIn() != null`, `fishing.currentState == BOBBING`.
    static HOOK: Cell<(bool, bool)> = const { Cell::new((false, false)) };
}

/// The own hook's state, whenever the game changes it.
pub fn hook_state(hooked: bool, bobbing: bool) {
    HOOK.set((hooked, bobbing));
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Idle,
    WaitingForBite,
    WaitingToReel,
}

#[derive(Clone, Copy)]
struct Rod {
    offhand: bool,
    slot: i32,
    score: u32,
}

struct AutoFish {
    auto_switch: Setting<bool>,
    anti_break: Setting<bool>,
    auto_cast: Setting<bool>,
    cast_delay: Setting<i32>,
    cast_delay_variance: Setting<i32>,
    catch_delay: Setting<i32>,
    catch_delay_variance: Setting<i32>,
    state: State,
    cast_delay_left: f64,
    catch_delay_left: f64,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Player, "auto-fish", "Automatically fishes for you."),
        |settings: &Settings| {
            let g = settings.default_group();
            AutoFish {
                auto_switch: g.add(boolean("auto-switch", "Automatically switch to a fishing rod.", true)),
                anti_break: g.add(boolean("anti-break", "Avoid using rods that would break if they were cast.", true)),
                auto_cast: g.add(boolean("auto-cast", "Automatically cast the fishing rod.", true)),
                cast_delay: g.add(
                    int("cast-delay", "How long to wait between recasts if the bobber fails to land in water.", 14)
                        .min(1)
                        .slider_max(60),
                ),
                cast_delay_variance: g.add(
                    int("cast-delay-variance", "Maximum amount of randomness added to cast delay.", 0)
                        .min(0)
                        .slider_max(30),
                ),
                catch_delay: g.add(
                    int("catch-delay", "How long to wait after hooking a fish to reel it in.", 6).min(1).slider_max(20),
                ),
                catch_delay_variance: g.add(
                    int("catch-delay-variance", "Maximum amount of randomness added to catch delay.", 0)
                        .min(0)
                        .slider_max(10),
                ),
                state: State::Idle,
                cast_delay_left: 0.0,
                catch_delay_left: 0.0,
            }
        },
    );
}

fn score_rod(stack: &ItemStack) -> u32 {
    ["luck_of_the_sea", "lure", "mending", "unbreaking"]
        .iter()
        .map(|e| inv::enchantment_level(Some(stack), &format!("minecraft:{e}")))
        .sum()
}

fn randomize_delay(delay: i32, variance: i32) -> f64 {
    const MAX_SD: f64 = 3.0;
    if variance == 0 {
        return f64::from(delay);
    }
    let scale = (-2.0 * (0.0001 + (1.0 - 0.0001) * utils::random()).ln()).sqrt();
    let angle = std::f64::consts::TAU * utils::random();
    let norm = (scale * angle.cos()).clamp(-MAX_SD, MAX_SD) / MAX_SD;
    // `Math.round(float)`: halves go up
    let delay = delay + ((norm * f64::from(variance)) as f32 + 0.5).floor() as i32;
    f64::from(delay.max(1))
}

impl AutoFish {
    fn usable(&self, host: &dyn ClientHost, stack: Option<&ItemStack>) -> bool {
        inv::is(host, stack, "minecraft:fishing_rod")
            && stack.is_some_and(|s| {
                !self.anti_break.get() || i64::from(s.damage()) != i64::from(inv::max_damage(host, s)) - 1
            })
    }

    fn best_rod(&self, host: &dyn ClientHost) -> Option<Rod> {
        let selected = inv::selected(host);
        let score = |slot: i32| {
            let stack = inv::stack(host, slot);
            if self.usable(host, stack.as_ref()) { stack.as_ref().map(score_rod) } else { None }
        };
        let mut best = score(selected).map(|score| Rod { offhand: false, slot: selected, score });
        for slot in (0..9).filter(|i| *i != selected) {
            if let Some(score) = score(slot).filter(|s| best.is_none_or(|b| *s > b.score)) {
                best = Some(Rod { offhand: false, slot, score });
            }
        }
        if let Some(score) = score(inv::OFFHAND).filter(|s| best.is_none_or(|b| *s > b.score)) {
            best = Some(Rod { offhand: true, slot: -1, score });
        }
        best
    }

    fn prepare(&self, host: &dyn ClientHost, rod: Rod) -> bool {
        if rod.offhand || rod.slot == inv::selected(host) {
            return true;
        }
        if !self.auto_switch.get() {
            return false;
        }
        inv::swap(host, rod.slot, false);
        rod.slot == inv::selected(host)
    }

    fn use_rod(&mut self, host: &dyn ClientHost) -> bool {
        let Some(rod) = self.best_rod(host) else { return false };
        if !self.prepare(host, rod) {
            return false;
        }
        game::use_item(rod.offhand);
        self.cast_delay_left = randomize_delay(self.cast_delay.get(), self.cast_delay_variance.get());
        true
    }

    fn idle(&mut self, host: &dyn ClientHost) {
        self.state = State::Idle;
        let Some(rod) = self.best_rod(host) else { return };
        if !self.prepare(host, rod) || !self.auto_cast.get() {
            return;
        }
        if self.cast_delay_left > 0.0 {
            self.cast_delay_left -= f64::from(tick_rate::get()) / 20.0;
            return;
        }
        if self.use_rod(host) {
            self.state = State::WaitingForBite;
        }
    }

    fn reel(&mut self, host: &dyn ClientHost) {
        if self.use_rod(host) {
            self.state = State::Idle;
        }
    }

    fn fishing(&mut self, host: &dyn ClientHost, biting: bool) {
        let (hooked, bobbing) = HOOK.get();
        match self.state {
            State::Idle => self.state = State::WaitingForBite,
            State::WaitingForBite => {
                if hooked {
                    self.reel(host);
                } else if bobbing && biting {
                    self.catch_delay_left = randomize_delay(self.catch_delay.get(), self.catch_delay_variance.get());
                    self.state = State::WaitingToReel;
                }
            }
            State::WaitingToReel => {
                if hooked {
                    self.reel(host);
                } else if self.catch_delay_left > 0.0 {
                    self.catch_delay_left -= f64::from(tick_rate::get()) / 20.0;
                } else {
                    self.reel(host);
                }
            }
        }
    }
}

impl Behaviour for AutoFish {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.state = State::Idle;
        self.cast_delay_left = 0.0;
        self.catch_delay_left = 0.0;
    }

    fn on_deactivate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.state = State::Idle;
    }

    fn tick_pre(&mut self, _: &Module, host: &mut dyn ClientHost) {
        let host = &*host;
        match host.client_session().client_fishing_hook() {
            Some(hook) => self.fishing(host, hook.biting),
            None => self.idle(host),
        }
    }
}
