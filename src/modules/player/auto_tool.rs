//! `systems.modules.player.AutoTool`.
use crate::module::{Behaviour, Category, Info, Module};
use crate::player_ops::{self, ToolFacts};
use crate::settings::{ListOf, Setting, Settings, boolean, int, list};
use crate::{inv, modules};
use mod_api::ClientHost;

crate::meteor_enum!(
    enum EnchantPreference { None => "None", Fortune => "Fortune", SilkTouch => "SilkTouch" }
);
crate::meteor_enum!(
    enum ListMode { Whitelist => "Whitelist", Blacklist => "Blacklist" }
);

/// Every `CropBlock`.
const CROPS: &[&str] = &[
    "minecraft:wheat",
    "minecraft:carrots",
    "minecraft:potatoes",
    "minecraft:beetroots",
    "minecraft:torchflower_crop",
];

struct AutoTool {
    prefer: Setting<EnchantPreference>,
    silk_touch_for_ender_chest: Setting<bool>,
    fortune_for_ores_crops: Setting<bool>,
    anti_break: Setting<bool>,
    break_durability: Setting<i32>,
    switch_back: Setting<bool>,
    switch_delay: Setting<i32>,
    list_mode: Setting<ListMode>,
    whitelist: Setting<Vec<String>>,
    blacklist: Setting<Vec<String>>,

    was_pressed: bool,
    should_switch: bool,
    ticks: i32,
    best_slot: i32,
}

pub fn register() {
    crate::modules::add(
        Info::new(
            Category::Player,
            "auto-tool",
            "Automatically switches to the most effective tool when performing an action.",
        ),
        AutoTool::new,
    );
}

/// `AutoTool.isTool(ItemStack)`.
pub fn is_tool(stack: &ToolFacts) -> bool {
    stack.digger || stack.item == "minecraft:shears"
}

fn is_fortunable(block: &str) -> bool {
    block != "minecraft:ancient_debris" && (modules::render::xray::ORES.contains(&block) || CROPS.contains(&block))
}

/// `AutoTool.getScore`. The bamboo parts of the Java are for swords, which `isTool` has refused
/// before them, so they never count there either.
pub fn get_score(
    stack: Option<&ToolFacts>,
    block: &str,
    silk_touch_ender_chest: bool,
    fortune_ore: bool,
    preference: EnchantPreference,
    good: &dyn Fn(&ToolFacts) -> bool,
) -> f64 {
    let Some(stack) = stack else { return -1.0 };
    if !good(stack) || !is_tool(stack) {
        return -1.0;
    }
    if !stack.correct
        && !(stack.item == "minecraft:shears" && player_ops::block_in_tag("minecraft:leaves", block)
            || player_ops::block_in_tag("minecraft:wool", block))
    {
        return -1.0;
    }
    if silk_touch_ender_chest && block == "minecraft:ender_chest" && stack.level("minecraft:silk_touch") == 0 {
        return -1.0;
    }
    if fortune_ore && is_fortunable(block) && stack.level("minecraft:fortune") == 0 {
        return -1.0;
    }
    let mut score = f64::from(stack.speed * 1000.0);
    for id in ["minecraft:unbreaking", "minecraft:efficiency", "minecraft:mending"] {
        score += f64::from(stack.level(id));
    }
    match preference {
        EnchantPreference::Fortune => score += f64::from(stack.level("minecraft:fortune")),
        EnchantPreference::SilkTouch => score += f64::from(stack.level("minecraft:silk_touch")),
        EnchantPreference::None => {}
    }
    score
}

impl AutoTool {
    fn new(settings: &Settings) -> Self {
        let g = settings.default_group();
        let w = settings.group("Whitelist");
        let prefer = g.add(EnchantPreference::setting(
            "prefer",
            "Either to prefer Silk Touch, Fortune, or none.",
            EnchantPreference::Fortune,
        ));
        let silk_touch_for_ender_chest = g.add(boolean(
            "silk-touch-for-ender-chest",
            "Mines Ender Chests only with the Silk Touch enchantment.",
            true,
        ));
        let fortune_for_ores_crops = g.add(boolean(
            "fortune-for-ores-and-crops",
            "Mines Ores and crops only with the Fortune enchantment.",
            false,
        ));
        let anti_break = g.add(boolean("anti-break", "Stops you from breaking your tool.", false));
        let anti = anti_break.clone();
        let break_durability = g.add(
            int("anti-break-percentage", "The durability percentage to stop using a tool.", 10)
                .range(1, 100)
                .slider(1, 100)
                .visible(move || anti.get()),
        );
        let switch_back = g.add(boolean(
            "switch-back",
            "Switches your hand to whatever was selected when releasing your attack key.",
            false,
        ));
        let switch_delay = g.add(int("switch-delay", "Delay in ticks before switching tools.", 0));
        let list_mode = w.add(ListMode::setting("list-mode", "Selection mode.", ListMode::Blacklist));
        let mode = list_mode.clone();
        let whitelist = w.add(
            list(ListOf::Item, "whitelist", "The tools you want to use.", &[])
                .visible(move || mode.get() == ListMode::Whitelist),
        );
        let mode = list_mode.clone();
        let blacklist = w.add(
            list(ListOf::Item, "blacklist", "The tools you don't want to use.", &[])
                .visible(move || mode.get() == ListMode::Blacklist),
        );
        AutoTool {
            prefer,
            silk_touch_for_ender_chest,
            fortune_for_ores_crops,
            anti_break,
            break_durability,
            switch_back,
            switch_delay,
            list_mode,
            whitelist,
            blacklist,
            was_pressed: false,
            should_switch: false,
            ticks: 0,
            best_slot: 0,
        }
    }

    fn should_stop_using(&self, stack: Option<&ToolFacts>) -> bool {
        self.anti_break.get()
            && stack.is_some_and(|s| s.max_damage - s.damage < s.max_damage * self.break_durability.get() / 100)
    }

    fn allows(&self, stack: Option<&ToolFacts>) -> bool {
        let item = stack.map_or("minecraft:air", |s| s.item.as_str());
        let listed = |l: &Vec<String>| l.iter().any(|i| i == item);
        match self.list_mode.get() {
            ListMode::Whitelist => self.whitelist.with(listed),
            ListMode::Blacklist => !self.blacklist.with(listed),
        }
    }

    fn score(&self, stack: Option<&ToolFacts>, block: &str) -> f64 {
        get_score(
            stack,
            block,
            self.silk_touch_for_ender_chest.get(),
            self.fortune_for_ores_crops.get(),
            self.prefer.get(),
            &|s| !self.should_stop_using(Some(s)),
        )
    }
}

impl Behaviour for AutoTool {
    fn tick_post(&mut self, _: &Module, host: &mut dyn ClientHost) {
        if modules::is_active("infinity-miner") {
            return;
        }
        let pressed = player_ops::key_down("key.attack");
        if self.switch_back.get() && !pressed && self.was_pressed && inv::previous_slot() != -1 {
            inv::swap_back(host);
            self.was_pressed = false;
            return;
        }
        if self.ticks <= 0 && self.should_switch && self.best_slot != -1 {
            inv::swap(host, self.best_slot, self.switch_back.get());
            self.should_switch = false;
        } else {
            self.ticks -= 1;
        }
        self.was_pressed = pressed;
    }

    fn start_breaking_high(&mut self, _: &Module, pos: [i32; 3], breakable: bool) -> bool {
        if modules::is_active("infinity-miner") || player_ops::creative() || !breakable {
            return false;
        }
        let block = player_ops::block_name(pos);
        let current = |block: &str| player_ops::tool_facts(player_ops::selected() as u8, block);
        let held = current(&block);
        let mut best_score = -1.0;
        self.best_slot = -1;
        for i in 0..9 {
            let stack = player_ops::tool_facts(i, &block);
            if !self.allows(stack.as_ref()) {
                continue;
            }
            let score = self.score(stack.as_ref(), &block);
            if score < 0.0 {
                continue;
            }
            if score > best_score {
                best_score = score;
                self.best_slot = i32::from(i);
            }
        }
        if (self.best_slot != -1 && best_score > self.score(held.as_ref(), &block))
            || self.should_stop_using(held.as_ref())
            || !held.as_ref().is_some_and(is_tool)
        {
            self.ticks = self.switch_delay.get();
            if self.ticks == 0 {
                inv::swap_from(player_ops::selected(), self.best_slot, true);
            } else {
                self.should_switch = true;
            }
        }
        let held = current(&block);
        if self.should_stop_using(held.as_ref()) && held.as_ref().is_some_and(is_tool) {
            player_ops::set_key("key.attack", false);
            return true;
        }
        false
    }
}
