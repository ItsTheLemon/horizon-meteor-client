//! `systems.modules.combat.Quiver`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::player::{HORIZONTAL, add};
use crate::settings::{ListOf, Setting, Settings, boolean, double, int, list};
use crate::{damage, game, inv, player, utils};
use mod_api::{ClientHost, ItemStack, HostBlockStates, StateCollision, Tag};

struct Quiver {
    effects: Setting<Vec<String>>,
    cooldown: Setting<i32>,
    check_effects: Setting<bool>,
    silent_bow: Setting<bool>,
    chat_info: Setting<bool>,
    only_in_holes: Setting<bool>,
    only_on_ground: Setting<bool>,
    min_health: Setting<f64>,
    arrow_slots: Vec<i32>,
    bow: inv::Found,
    was_mainhand: bool,
    was_hotbar: bool,
    timer: i32,
    prev_slot: i32,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "quiver", "Shoots arrows at yourself."),
        |settings: &Settings| {
            let g = settings.default_group();
            let s = settings.group("Safety");
            Quiver {
                effects: g.add(list(
                    ListOf::StatusEffect,
                    "effects",
                    "Which effects to shoot you with.",
                    &["minecraft:strength"],
                )),
                cooldown: g.add(
                    int("cooldown", "How many ticks between shooting effects (19 minimum for NCP).", 10)
                        .range(0, 40)
                        .slider(0, 40),
                ),
                check_effects: g.add(boolean(
                    "check-effects",
                    "Won't shoot you with effects you already have.",
                    true,
                )),
                silent_bow: g.add(boolean("silent-bow", "Takes a bow from your inventory to quiver.", true)),
                chat_info: g.add(boolean("chat-info", "Sends info about quiver checks in chat.", false)),
                only_in_holes: s.add(boolean("only-in-holes", "Only quiver when you're in a hole.", true)),
                only_on_ground: s.add(boolean("only-on-ground", "Only quiver when you're on the ground.", true)),
                min_health: s.add(
                    double("min-health", "How much health you must have to quiver.", 10.0).range(0, 36).slider(0, 36),
                ),
                arrow_slots: Vec::new(),
                bow: inv::Found { slot: -1, count: 0 },
                was_mainhand: true,
                was_hotbar: false,
                timer: 0,
                prev_slot: -1,
            }
        },
    );
}

/// `PotionContents.getAllEffects().iterator().next()`: the potion's first effect, else the first of its own.
fn first_effect(host: &dyn ClientHost, stack: &ItemStack) -> Option<String> {
    let text = |t: &Tag| -> Option<String> {
        if let Tag::String(s) = t { Some(s.to_string_lossy().to_string()) } else { None }
    };
    let contents = match inv::component(host, stack, "minecraft:potion_contents")? {
        Tag::Compound(c) => c,
        other => return game::potion_effect(&text(&other)?),
    };
    let field = |name: &str| contents.iter().find(|(k, _)| k.to_string_lossy() == name).map(|(_, v)| v);
    if let Some(effect) = field("potion").and_then(text).and_then(|p| game::potion_effect(&p)) {
        return Some(effect);
    }
    let Some(Tag::List(own)) = field("custom_effects") else { return None };
    let Some(Tag::Compound(first)) = own.iter().next() else { return None };
    first.iter().find(|(k, _)| k.to_string_lossy() == "id").and_then(|(_, v)| text(v))
}

/// `hasCollision` of the block, which is of all its states: whether any of them has a shape.
fn has_collision(host: &dyn ClientHost, pos: [i32; 3]) -> bool {
    let block = host.client_session().client_level().and_then(|l| l.block(host, pos));
    let states = block.and_then(|b| host.block_states().states_of(b));
    states.is_some_and(|states| {
        states.iter().any(|s| match host.block_states().collision(s) {
            Some(StateCollision::Fixed(boxes)) => !boxes.is_empty(),
            Some(_) => true,
            None => false,
        })
    })
}

fn is_surrounded(host: &dyn ClientHost) -> bool {
    let feet = player::block_position(host);
    HORIZONTAL.iter().all(|&d| {
        matches!(
            player::block_id(host, add(feet, d)).as_str(),
            "minecraft:obsidian"
                | "minecraft:bedrock"
                | "minecraft:respawn_anchor"
                | "minecraft:crying_obsidian"
                | "minecraft:netherite_block"
        )
    })
}

impl Quiver {
    fn should_quiver(&self, m: &Module, host: &mut dyn ClientHost) -> bool {
        let feet = player::block_position(host);
        let problem = if !self.bow.found() || (!self.bow.is_hotbar() && !self.silent_bow.get()) {
            "Couldn't find a usable bow, disabling."
        } else if has_collision(host, add(feet, [0, 1, 0])) || has_collision(host, add(feet, [0, 2, 0])) {
            "Not enough space to quiver, disabling."
        } else if f64::from(player::total_health(host)) < self.min_health.get() {
            "Not enough health to quiver, disabling."
        } else if self.only_on_ground.get() && !player::on_ground(host) {
            "You are not on the ground, disabling."
        } else if self.only_in_holes.get() && !is_surrounded(host) {
            "You are not in a hole, disabling."
        } else {
            return true;
        };
        if self.chat_info.get() {
            m.error(host, problem);
        }
        m.queue_toggle();
        false
    }
}

impl Behaviour for Quiver {
    fn on_activate(&mut self, m: &Module, host: &mut dyn ClientHost) {
        self.was_mainhand = true;
        self.was_hotbar = false;
        self.prev_slot = -1;
        self.bow = inv::find_item(host, &["minecraft:bow"]);
        if !self.should_quiver(m, host) {
            return;
        }
        game::set_use_key(host, false);
        game::release_item();
        self.prev_slot = self.bow.slot;
        self.was_hotbar = self.bow.is_hotbar();
        self.timer = 0;
        if self.bow.slot != inv::selected(host) {
            self.was_mainhand = false;
            if self.was_hotbar {
                inv::swap(host, self.bow.slot, true);
            } else {
                let selected = inv::selected(host);
                inv::move_(host, selected, self.prev_slot);
            }
        }
        self.arrow_slots.clear();
        let Some(me) = utils::me(host) else { return };
        let mut used: Vec<String> = Vec::new();
        for i in (inv::HOTBAR_START..=inv::OFFHAND).rev() {
            if (36..40).contains(&i) || i == inv::selected(host) {
                continue;
            }
            let stack = inv::stack(host, i);
            let Some(stack) = stack.filter(|s| inv::is(host, Some(s), "minecraft:tipped_arrow")) else { continue };
            let Some(effect) = first_effect(host, &stack) else { continue };
            if self.effects.with(|e| e.contains(&effect))
                && !used.contains(&effect)
                && (!self.check_effects.get() || damage::effect(host, me, &effect).is_none())
            {
                used.push(effect);
                self.arrow_slots.push(i);
            }
        }
    }

    fn on_deactivate(&mut self, _m: &Module, host: &mut dyn ClientHost) {
        game::set_use_key(host, false);
        if !self.was_mainhand {
            if self.was_hotbar {
                inv::swap_back(host);
            } else if self.prev_slot != -1 {
                let selected = inv::selected(host);
                inv::move_(host, selected, self.prev_slot);
            }
        }
    }

    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        self.bow = inv::find_item(host, &["minecraft:bow"]);
        if !self.should_quiver(m, host) {
            return;
        }
        let Some(&slot) = self.arrow_slots.first() else {
            m.queue_toggle();
            return;
        };
        if self.timer > 0 {
            self.timer -= 1;
            return;
        }
        if !game::use_key() {
            if slot != 9 {
                inv::move_(host, slot, 9);
            }
            game::set_use_key(host, true);
        } else if f64::from(game::bow_power()) >= 0.12 {
            self.arrow_slots.remove(0);
            let yaw = game::look()[0];
            game::send_move(host, None, Some([yaw, -90.0]), None);
            game::set_use_key(host, false);
            game::release_item();
            if slot != 9 {
                inv::move_(host, 9, slot);
            }
            self.timer = self.cooldown.get();
        }
    }
}
