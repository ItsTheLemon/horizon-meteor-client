//! `systems.modules.render.Xray`: its settings. The blocks themselves are drawn by
//! `native/terrain.rs`; Meteor's white lightmap is fullbright.
use super::terrain;
use crate::module::{Behaviour, Category, Info, Module};
use crate::settings::{ListOf, Setting, Settings, boolean, int, list};
use mod_api::ClientHost;
use std::cell::RefCell;

crate::meteor_enum!(
    enum FluidOpacity { None => "None", Water => "Water", Lava => "Lava", Both => "Both" }
);

/// `Xray.ORES`.
pub const ORES: &[&str] = &[
    "minecraft:coal_ore",
    "minecraft:deepslate_coal_ore",
    "minecraft:iron_ore",
    "minecraft:deepslate_iron_ore",
    "minecraft:gold_ore",
    "minecraft:deepslate_gold_ore",
    "minecraft:lapis_ore",
    "minecraft:deepslate_lapis_ore",
    "minecraft:redstone_ore",
    "minecraft:deepslate_redstone_ore",
    "minecraft:diamond_ore",
    "minecraft:deepslate_diamond_ore",
    "minecraft:emerald_ore",
    "minecraft:deepslate_emerald_ore",
    "minecraft:copper_ore",
    "minecraft:deepslate_copper_ore",
    "minecraft:nether_gold_ore",
    "minecraft:nether_quartz_ore",
    "minecraft:ancient_debris",
];

/// The settings while the module is on.
pub struct Want {
    pub blocks: Vec<String>,
    pub opacity: i32,
    /// `shouldApplyFluidOpacity`
    pub water: bool,
    pub lava: bool,
    pub exposed_only: bool,
}

pub fn want() -> Option<Want> {
    if !crate::modules::is_active("xray") {
        return None;
    }
    VALUES.with_borrow(|v| {
        v.as_ref().map(|v| {
            let fluid = v.fluid_opacity.get();
            Want {
                blocks: v.blocks.get(),
                opacity: v.opacity.get(),
                water: matches!(fluid, FluidOpacity::Water | FluidOpacity::Both),
                lava: matches!(fluid, FluidOpacity::Lava | FluidOpacity::Both),
                exposed_only: v.exposed_only.get(),
            }
        })
    })
}

struct Values {
    blocks: Setting<Vec<String>>,
    opacity: Setting<i32>,
    fluid_opacity: Setting<FluidOpacity>,
    exposed_only: Setting<bool>,
}

thread_local! {
    static VALUES: RefCell<Option<Values>> = const { RefCell::new(None) };
}

struct Xray;

pub fn register() {
    crate::modules::add(Info::new(Category::Render, "xray", "Only renders specified blocks. Good for mining."), Xray::new);
}

impl Xray {
    fn new(settings: &Settings) -> Self {
        let sg = settings.default_group();
        let blocks = sg.add(list(ListOf::Block, "whitelist", "Which blocks to show x-rayed.", ORES).on_changed(|_| terrain::changed()));
        let opacity = sg.add(
            int("opacity", "The opacity for all other blocks. [Official Horizon has no see-through terrain: anything below 255 hides them]", 25).range(0, 255).slider_max(255).on_changed(|_| terrain::changed()),
        );
        let fluid_opacity = sg.add(
            FluidOpacity::setting("fluid-opacity", "Which fluids should use xray opacity.", FluidOpacity::Both)
                .on_changed(|_| terrain::changed()),
        );
        let exposed_only = sg.add(boolean("exposed-only", "Show only exposed ores.", false).on_changed(|_| terrain::changed()));
        VALUES.set(Some(Values { blocks, opacity, fluid_opacity, exposed_only }));
        Xray
    }
}

impl Behaviour for Xray {
    fn on_activate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        crate::utils::want_fullbright(host, 1, true);
    }

    fn on_deactivate(&mut self, _: &Module, host: &mut dyn ClientHost) {
        crate::utils::want_fullbright(host, 1, false);
    }

    fn widget(&self) -> Option<crate::gui::widget::VList> {
        terrain::shader_warning()
    }
}
