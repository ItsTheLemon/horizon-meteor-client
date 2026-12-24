//! `systems.modules.combat.Burrow`.
use super::surround::replaceable;
use crate::module::{Behaviour, Category, Info, Module};
use crate::modules::world::timer;
use crate::settings::{Setting, Settings, boolean, double};
use crate::{game, interact, inv, place, player, rotations};
use mod_api::{ClientHost, KeyAction};

crate::meteor_enum! {
    pub enum Block { EChest => "EChest", Obsidian => "Obsidian", Anvil => "Anvil", Held => "Held" }
}

/// What the burrowing itself reads, which may come after the module is off.
#[derive(Clone)]
struct Burrower {
    block: Setting<Block>,
    instant: Setting<bool>,
    rubberband_height: Setting<f64>,
    center: Setting<bool>,
}

struct Burrow {
    how: Burrower,
    automatic: Setting<bool>,
    trigger_height: Setting<f64>,
    timer: Setting<f64>,
    only_in_hole: Setting<bool>,
    rotate: Setting<bool>,
    pos: [i32; 3],
    should_burrow: bool,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "burrow", "Attempts to clip you into a block."),
        Burrow::new,
    );
}

fn check_head(host: &dyn ClientHost) -> bool {
    let [x, y, z] = player::position(host);
    [(0.3, 0.3), (0.3, -0.3), (-0.3, -0.3), (-0.3, 0.3)]
        .iter()
        .all(|(dx, dz)| replaceable(host, [x + dx, y + 2.3, z + dz].map(|c| c.floor() as i32)))
}

impl Burrower {
    fn item(&self, host: &dyn ClientHost) -> inv::Found {
        match self.block.get() {
            Block::EChest => inv::find_item_in_hotbar(host, &["minecraft:ender_chest"]),
            Block::Anvil => inv::find_in_hotbar(host, &|s| super::is_anvil(host, s)),
            Block::Held => {
                inv::Found { slot: inv::selected(host), count: inv::main_hand(host).map_or(0, |s| s.count()) }
            }
            Block::Obsidian => {
                inv::find_item_in_hotbar(host, &["minecraft:obsidian", "minecraft:crying_obsidian"])
            }
        }
    }

    fn burrow(&self, host: &mut dyn ClientHost, pos: [i32; 3]) {
        if self.center.get() {
            player::center_player(host);
        }
        let instant = self.instant.get();
        let up = |host: &dyn ClientHost, by: f64| {
            let [x, y, z] = player::position(host);
            [x, y + by, z]
        };
        if instant {
            for by in [0.4, 0.75, 1.01, 1.15] {
                game::send_move(host, Some(up(host, by)), None, Some(false));
            }
        }
        let block = self.item(host);
        if !inv::stack(host, block.slot).is_some_and(|s| place::block_of(host, &s).is_some()) {
            return;
        }
        inv::swap(host, block.slot, true);
        place::interact(pos, [0, 1, 0], pos.map(f64::from), false, false);
        inv::swap_back(host);
        let to = up(host, self.rubberband_height.get());
        if instant {
            game::send_move(host, Some(to), None, Some(false));
        } else {
            // absSnapTo
            game::set_position(to);
            if let Some(me) = crate::motion::me() {
                me.set(crate::motion::Set::OldPosition(to));
            }
        }
    }
}

impl Burrow {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let block = g.add(Block::setting("block-to-use", "The block to use for Burrow.", Block::EChest));
        let instant = g.add(boolean("instant", "Jumps with packets rather than vanilla jump.", true));
        let automatic = g.add(boolean(
            "automatic",
            "Automatically burrows on activate rather than waiting for jump.",
            true,
        ));
        let trigger_height = g.add(
            double("trigger-height", "How high you have to jump before a rubberband is triggered.", 1.12)
                .range(0.01, 1.4)
                .slider(0.01, 1.4),
        );
        let rubberband_height = g.add(
            double("rubberband-height", "How far to attempt to cause rubberband.", 12.0).slider_min(-30).slider_max(30),
        );
        let timer = g.add(double("timer", "Timer override.", 1.0).min(0.01).slider(0.01, 10.0));
        let only_in_hole =
            g.add(boolean("only-in-holes", "Stops you from burrowing when not in a hole.", false));
        let center =
            g.add(boolean("center", "Centers you to the middle of the block before burrowing.", true));
        let rotate = g.add(boolean("rotate", "Faces the block you place server-side.", true));
        Burrow {
            how: Burrower { block, instant, rubberband_height, center },
            automatic,
            trigger_height,
            timer,
            only_in_hole,
            rotate,
            pos: [0; 3],
            should_burrow: false,
        }
    }
}

impl Behaviour for Burrow {
    fn on_activate(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let feet = player::block_position(host);
        let item = self.how.item(host);
        let problem = if !replaceable(host, feet) {
            Some("Already burrowed, disabling.")
        } else if !player::is_in_hole(host, false) && self.only_in_hole.get() {
            Some("Not in a hole, disabling.")
        } else if !check_head(host) {
            Some("Not enough headroom to burrow, disabling.")
        } else if !item.is_hotbar() && !item.is_offhand() {
            Some("No burrow block found, disabling.")
        } else {
            None
        };
        if let Some(problem) = problem {
            m.error(host, problem);
            m.queue_toggle();
            return;
        }
        self.pos = feet;
        timer::set_override(self.timer.get());
        self.should_burrow = false;
        if !self.automatic.get() {
            m.info(host, "Waiting for manual jump.");
        } else if self.how.instant.get() {
            self.should_burrow = true;
        } else {
            game::jump();
        }
    }

    fn on_deactivate(&mut self, _m: &Module, _host: &mut dyn ClientHost) {
        timer::set_override(timer::OFF);
    }

    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let instant = self.how.instant.get();
        if !instant {
            self.should_burrow = player::position(host)[1] > f64::from(self.pos[1]) + self.trigger_height.get();
        }
        if !self.should_burrow && instant {
            self.pos = player::block_position(host);
        }
        if self.should_burrow {
            let (how, pos) = (self.how.clone(), self.pos);
            if self.rotate.get() {
                let (yaw, pitch) = interact::angles_to(host, player::block_position(host)).unwrap_or_default();
                rotations::rotate_then(yaw, pitch, 50, move |host| how.burrow(host, pos));
            } else {
                how.burrow(host, pos);
            }
            m.queue_toggle();
        }
    }

    fn key(&mut self, _m: &Module, host: &mut dyn ClientHost, event: &mod_api::InputKeyEvent<'_>) {
        if self.how.instant.get() && !self.should_burrow {
            let jumps = |host: &dyn ClientHost| {
                host.all_keybinds().iter().any(|b| b.owner.is_empty() && b.id == "key.jump" && b.key == event.key)
            };
            if event.action == KeyAction::Press && jumps(host) {
                self.should_burrow = true;
            }
            self.pos = player::block_position(host);
        }
    }
}
