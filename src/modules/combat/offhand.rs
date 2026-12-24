//! `systems.modules.combat.Offhand`.
use super::auto_totem::{self, TOTEM};
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{Setting, Settings, boolean, double, int};
use crate::{inv, player};
use mod_api::ClientHost;

crate::meteor_enum! {
    pub enum Item {
        EGap => "EGap",
        Gap => "Gap",
        Crystal => "Crystal",
        Totem => "Totem",
        Shield => "Shield",
        Potion => "Potion",
    }
}

impl Item {
    fn id(self) -> &'static str {
        match self {
            Self::EGap => "minecraft:enchanted_golden_apple",
            Self::Gap => "minecraft:golden_apple",
            Self::Crystal => "minecraft:end_crystal",
            Self::Totem => TOTEM,
            Self::Shield => "minecraft:shield",
            Self::Potion => "minecraft:potion",
        }
    }
}

struct Offhand {
    delay: Setting<i32>,
    item: Setting<Item>,
    hotbar: Setting<bool>,
    right_gapple: Setting<bool>,
    sword_gap: Setting<bool>,
    always_sword_gap: Setting<bool>,
    always_pot: Setting<bool>,
    potion_click: Setting<bool>,
    min_health: Setting<f64>,
    elytra: Setting<bool>,
    falling: Setting<bool>,
    explosion: Setting<bool>,
    clicking: bool,
    sent_message: bool,
    current: Item,
    locked: bool,
    ticks: i32,
}

pub fn register() {
    crate::modules::add(
        Info::new(Category::Combat, "offhand", "Allows you to hold specified items in your offhand."),
        Offhand::new,
    );
}

impl Offhand {
    fn new(settings: &Settings) -> Self {
        let g = settings.group("Combat");
        let t = settings.group("Totem");
        let delay = g.add(
            int("item-switch-delay", "The delay in ticks between slot movements.", 0).min(0).slider_max(20),
        );
        let item = g.add(Item::setting("item", "Which item to hold in your offhand.", Item::Crystal));
        let hotbar = g.add(boolean("hotbar", "Whether to use items from your hotbar.", false));
        let right_gapple = g.add(boolean(
            "right-gapple",
            "Will switch to a gapple when holding right click.(DO NOT USE WITH POTION ON)",
            false,
        ));
        let right = right_gapple.clone();
        let sword_gap = g.add(
            boolean("sword-gapple", "Will switch to a gapple when holding a sword and right click.", false)
                .visible(move || right.get()),
        );
        let right = right_gapple.clone();
        let always_sword_gap = g.add(
            boolean("always-gap-on-sword", "Holds an Enchanted Golden Apple when you are holding a sword.", false)
                .visible(move || !right.get()),
        );
        let (right, gap) = (right_gapple.clone(), always_sword_gap.clone());
        let always_pot = g.add(
            boolean("always-pot-on-sword", "Will switch to a potion when holding a sword", false)
                .visible(move || !right.get() && !gap.get()),
        );
        let (right, gap, pot) = (right_gapple.clone(), always_sword_gap.clone(), always_pot.clone());
        let potion_click = g.add(
            boolean("sword-pot", "Will switch to a potion when holding a sword and right click.", false)
                .visible(move || !right.get() && !pot.get() && !gap.get()),
        );
        Offhand {
            delay,
            item,
            hotbar,
            right_gapple,
            sword_gap,
            always_sword_gap,
            always_pot,
            potion_click,
            min_health: t.add(
                double("min-health", "Will hold a totem when below this amount of health.", 10.0)
                    .range(0, 36)
                    .slider(0, 36),
            ),
            elytra: t.add(boolean("elytra", "Will always hold a totem while flying with an elytra.", false)),
            falling: t.add(boolean("falling", "Will hold a totem if fall damage could kill you.", false)),
            explosion: t.add(boolean("explosion", "Will hold a totem when explosion damage could kill you.", true)),
            clicking: false,
            sent_message: false,
            current: Item::Crystal,
            locked: false,
            ticks: 0,
        }
    }

    /// The item to hold now.
    fn wanted(&self, host: &dyn ClientHost) -> Item {
        let held = inv::main_hand(host);
        let sword = inv::in_tag(host, held.as_ref(), "minecraft:swords");
        let sword_or_axe = sword || inv::in_tag(host, held.as_ref(), "minecraft:axes");
        if self.right_gapple.get() {
            if !self.locked && self.clicking && (sword || !self.sword_gap.get()) {
                return Item::EGap;
            }
        } else if sword_or_axe && self.always_sword_gap.get() {
            return Item::EGap;
        } else if self.potion_click.get() {
            if !self.locked && sword && self.clicking {
                return Item::Potion;
            }
        } else if sword_or_axe && self.always_pot.get() {
            return Item::Potion;
        }
        self.item.get()
    }
}

/// `usableItem()`.
fn usable_item(host: &dyn ClientHost) -> bool {
    let held = inv::main_hand(host);
    ["minecraft:bow", "minecraft:trident", "minecraft:crossbow"].iter().any(|id| inv::is(host, held.as_ref(), id))
        || held.is_some_and(|s| inv::is_food(host, s.item()))
}

impl Behaviour for Offhand {
    fn on_activate(&mut self, _: &Module, _: &mut dyn ClientHost) {
        self.ticks = 0;
        self.sent_message = false;
        self.clicking = false;
        self.current = self.item.get();
    }

    fn tick_priorities(&self) -> &'static [i32] {
        &[1199]
    }

    fn tick_pre(&mut self, m: &Module, host: &mut dyn ClientHost) {
        let result = inv::find_item(host, &[TOTEM]);
        if result.count == 0 {
            self.locked = false;
        } else if self.ticks > self.delay.get() {
            let reductions = player::possible_health_reductions(host, self.explosion.get(), self.falling.get());
            let low = f64::from(player::total_health(host) - reductions) <= self.min_health.get();
            let ely = self.elytra.get()
                && inv::is(host, inv::stack(host, 38).as_ref(), "minecraft:elytra")
                && host.local_is_fall_flying();
            self.locked = low || ely;
            if self.locked && !inv::is(host, inv::main_hand(host).as_ref(), TOTEM) {
                inv::move_(host, result.slot, inv::OFFHAND);
            }
            self.ticks = 0;
            return;
        }
        self.ticks += 1;

        self.current = self.wanted(host);
        let id = self.current.id();
        if inv::is(host, inv::off_hand(host).as_ref(), id) || self.ticks < self.delay.get() {
            return;
        }
        if !self.locked {
            let key = inv::key(host, id);
            let start = if self.hotbar.get() { 0 } else { 9 };
            let item = inv::find_range(host, &|s| s.is_some_and(|s| Some(s.item()) == key), start, 35);
            if !item.found() {
                if !self.sent_message {
                    m.warning(host, "Chosen item not found.");
                    self.sent_message = true;
                }
            } else if self.clicking || !auto_totem::is_locked() && !item.is_offhand() {
                inv::move_(host, item.slot, inv::OFFHAND);
                self.sent_message = false;
            }
            self.ticks = 0;
            return;
        }
        self.ticks += 1;
    }

    fn mouse_button(&mut self, _: &Module, host: &mut dyn ClientHost, key: &str, pressed: bool) {
        self.clicking = host.current_screen().is_none()
            && !auto_totem::is_locked()
            && !usable_item(host)
            && !player::is_using_item(host)
            && pressed
            && key == "key.mouse.right";
    }

    fn info_string(&self) -> Option<String> {
        Some(self.item.get().text().to_owned())
    }
}
