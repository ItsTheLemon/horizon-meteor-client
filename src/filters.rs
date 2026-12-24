//! The predicates list settings give their pickers. Java asks for a block's or item's class; these are
//! the ones Minecraft 26.3 has of each.
use mod_api::ClientHost;
use mod_api::HostBlockStates;

fn any(of: &[&str], id: &str) -> bool {
    id.strip_prefix("minecraft:").is_some_and(|id| of.contains(&id))
}
fn component(host: &dyn ClientHost, id: &str, name: &str) -> bool {
    crate::inv::key(host, id).is_some_and(|k| host.item_default_component(k, name).is_some())
}

/// `EntityUtils.isAttackable`
pub fn attackable(_: &dyn ClientHost, id: &str) -> bool {
    !any(NOT_ATTACKABLE, id)
}
const NOT_ATTACKABLE: &[&str] = &[
    "area_effect_cloud", "arrow", "falling_block", "firework_rocket", "item", "llama_spit", "spectral_arrow", "ender_pearl",
    "experience_bottle", "splash_potion", "lingering_potion", "trident", "lightning_bolt", "fishing_bobber", "experience_orb",
    "egg",
];

/// `EntityUtils.isRideable`
pub fn rideable(_: &dyn ClientHost, id: &str) -> bool {
    any(RIDEABLE, id)
}
const RIDEABLE: &[&str] = &[
    "pig", "strider", "horse", "donkey", "mule", "skeleton_horse", "zombie_horse", "llama", "trader_llama", "camel", "camel_husk",
    "minecart", "oak_boat", "spruce_boat", "birch_boat", "jungle_boat", "acacia_boat", "cherry_boat", "dark_oak_boat",
    "pale_oak_boat", "mangrove_boat", "bamboo_raft", "acacia_chest_boat", "birch_chest_boat", "cherry_chest_boat",
    "dark_oak_chest_boat", "jungle_chest_boat", "mangrove_chest_boat", "oak_chest_boat", "pale_oak_chest_boat", "spruce_chest_boat",
    "bamboo_chest_raft", "nautilus", "zombie_nautilus", "happy_ghast",
];

/// `AutoSmelter.fuelItemFilter`
pub fn fuel(host: &dyn ClientHost, id: &str) -> bool {
    component(host, id, "minecraft:cooking_fuel")
}

/// `AutoSmelter.smeltableItemFilter`: `RecipePropertySet.FURNACE_INPUT`.
pub fn smeltable(host: &dyn ClientHost, id: &str) -> bool {
    host.client_session().client_level().is_some() && any(SMELTABLE, id)
}
const SMELTABLE: &[&str] = &[
    "stone", "cobbled_deepslate", "cobblestone", "sand", "red_sand", "coal_ore", "deepslate_coal_ore", "iron_ore",
    "deepslate_iron_ore", "copper_ore", "deepslate_copper_ore", "gold_ore", "deepslate_gold_ore", "redstone_ore",
    "deepslate_redstone_ore", "emerald_ore", "deepslate_emerald_ore", "lapis_ore", "deepslate_lapis_ore", "diamond_ore",
    "deepslate_diamond_ore", "nether_gold_ore", "nether_quartz_ore", "ancient_debris", "oak_log", "spruce_log", "birch_log",
    "jungle_log", "acacia_log", "cherry_log", "pale_oak_log", "dark_oak_log", "mangrove_log", "poplar_log", "stripped_oak_log",
    "stripped_spruce_log", "stripped_birch_log", "stripped_jungle_log", "stripped_acacia_log", "stripped_cherry_log",
    "stripped_dark_oak_log", "stripped_pale_oak_log", "stripped_mangrove_log", "stripped_poplar_log", "stripped_oak_wood",
    "stripped_spruce_wood", "stripped_birch_wood", "stripped_jungle_wood", "stripped_acacia_wood", "stripped_cherry_wood",
    "stripped_dark_oak_wood", "stripped_pale_oak_wood", "stripped_mangrove_wood", "stripped_poplar_wood", "oak_wood", "spruce_wood",
    "birch_wood", "jungle_wood", "acacia_wood", "cherry_wood", "pale_oak_wood", "dark_oak_wood", "mangrove_wood", "poplar_wood",
    "oak_leaves", "spruce_leaves", "birch_leaves", "jungle_leaves", "acacia_leaves", "cherry_leaves", "dark_oak_leaves",
    "pale_oak_leaves", "mangrove_leaves", "red_poplar_leaves", "orange_poplar_leaves", "yellow_poplar_leaves", "azalea_leaves",
    "flowering_azalea_leaves", "wet_sponge", "sandstone", "sea_pickle", "kelp", "cactus", "clay", "netherrack", "basalt",
    "stone_bricks", "deepslate_bricks", "deepslate_tiles", "resin_clump", "nether_bricks", "quartz_block", "white_terracotta",
    "orange_terracotta", "magenta_terracotta", "light_blue_terracotta", "yellow_terracotta", "lime_terracotta", "pink_terracotta",
    "gray_terracotta", "light_gray_terracotta", "cyan_terracotta", "purple_terracotta", "blue_terracotta", "brown_terracotta",
    "green_terracotta", "red_terracotta", "black_terracotta", "red_sandstone", "raw_iron", "raw_copper", "raw_gold", "copper_sword",
    "copper_shovel", "copper_pickaxe", "copper_axe", "copper_hoe", "golden_sword", "golden_shovel", "golden_pickaxe", "golden_axe",
    "golden_hoe", "iron_sword", "iron_shovel", "iron_pickaxe", "iron_axe", "iron_hoe", "copper_helmet", "copper_chestplate",
    "copper_leggings", "copper_boots", "chainmail_helmet", "chainmail_chestplate", "chainmail_leggings", "chainmail_boots",
    "iron_helmet", "iron_chestplate", "iron_leggings", "iron_boots", "golden_helmet", "golden_chestplate", "golden_leggings",
    "golden_boots", "porkchop", "clay_ball", "cod", "salmon", "beef", "chicken", "potato", "rabbit", "copper_horse_armor",
    "iron_horse_armor", "golden_horse_armor", "mutton", "chorus_fruit", "copper_spear", "iron_spear", "golden_spear",
    "iron_nautilus_armor", "golden_nautilus_armor", "copper_nautilus_armor", "polished_blackstone_bricks",
];

/// `Trajectories.itemFilter`
pub fn projectile(_: &dyn ClientHost, id: &str) -> bool {
    crate::modules::render::trajectories::ITEMS.contains(&id)
}

/// `Collisions.blockFilter`
pub fn collisions(_: &dyn ClientHost, id: &str) -> bool {
    any(COLLISIONS, id)
}
const COLLISIONS: &[&str] = &[
    "powered_rail", "detector_rail", "cobweb", "fire", "soul_fire", "rail", "stone_pressure_plate", "oak_pressure_plate",
    "spruce_pressure_plate", "birch_pressure_plate", "jungle_pressure_plate", "acacia_pressure_plate", "cherry_pressure_plate",
    "dark_oak_pressure_plate", "pale_oak_pressure_plate", "mangrove_pressure_plate", "poplar_pressure_plate",
    "bamboo_pressure_plate", "cactus", "oak_trapdoor", "spruce_trapdoor", "birch_trapdoor", "jungle_trapdoor", "acacia_trapdoor",
    "cherry_trapdoor", "dark_oak_trapdoor", "pale_oak_trapdoor", "mangrove_trapdoor", "poplar_trapdoor", "bamboo_trapdoor",
    "cauldron", "water_cauldron", "lava_cauldron", "powder_snow_cauldron", "tripwire_hook", "tripwire",
    "light_weighted_pressure_plate", "heavy_weighted_pressure_plate", "activator_rail", "iron_trapdoor", "campfire",
    "soul_campfire", "sweet_berry_bush", "crimson_pressure_plate", "warped_pressure_plate", "crimson_trapdoor", "warped_trapdoor",
    "honey_block", "polished_blackstone_pressure_plate", "powder_snow", "copper_trapdoor", "exposed_copper_trapdoor",
    "weathered_copper_trapdoor", "oxidized_copper_trapdoor", "waxed_copper_trapdoor", "waxed_exposed_copper_trapdoor",
    "waxed_weathered_copper_trapdoor", "waxed_oxidized_copper_trapdoor",
];

/// `SpawnProofer.filterBlocks`: not opaque, or a light.
pub fn spawn_proof(host: &dyn ClientHost, id: &str) -> bool {
    let states = host.block_states();
    any(NON_OPAQUE, id)
        || host.block_key(id).and_then(|b| host.block_state_default(b)).and_then(|s| states.light_emission(s)).is_some_and(|l| l > 0)
}
const NON_OPAQUE: &[&str] = &[
    "glass", "powered_rail", "detector_rail", "white_wool_slab", "orange_wool_slab", "magenta_wool_slab", "light_blue_wool_slab",
    "yellow_wool_slab", "lime_wool_slab", "pink_wool_slab", "gray_wool_slab", "light_gray_wool_slab", "cyan_wool_slab",
    "purple_wool_slab", "blue_wool_slab", "brown_wool_slab", "green_wool_slab", "red_wool_slab", "black_wool_slab", "rail", "lever",
    "stone_pressure_plate", "oak_pressure_plate", "spruce_pressure_plate", "birch_pressure_plate", "jungle_pressure_plate",
    "acacia_pressure_plate", "cherry_pressure_plate", "dark_oak_pressure_plate", "pale_oak_pressure_plate",
    "mangrove_pressure_plate", "poplar_pressure_plate", "bamboo_pressure_plate", "stone_button", "repeater", "white_stained_glass",
    "orange_stained_glass", "magenta_stained_glass", "light_blue_stained_glass", "yellow_stained_glass", "lime_stained_glass",
    "pink_stained_glass", "gray_stained_glass", "light_gray_stained_glass", "cyan_stained_glass", "purple_stained_glass",
    "blue_stained_glass", "brown_stained_glass", "green_stained_glass", "red_stained_glass", "black_stained_glass",
    "resin_brick_slab", "tripwire", "oak_button", "spruce_button", "birch_button", "jungle_button", "acacia_button",
    "cherry_button", "dark_oak_button", "pale_oak_button", "mangrove_button", "poplar_button", "bamboo_button",
    "light_weighted_pressure_plate", "heavy_weighted_pressure_plate", "comparator", "activator_rail", "prismarine_slab",
    "prismarine_brick_slab", "dark_prismarine_slab", "white_carpet", "orange_carpet", "magenta_carpet", "light_blue_carpet",
    "yellow_carpet", "lime_carpet", "pink_carpet", "gray_carpet", "light_gray_carpet", "cyan_carpet", "purple_carpet",
    "blue_carpet", "brown_carpet", "green_carpet", "red_carpet", "black_carpet", "oak_slab", "spruce_slab", "birch_slab",
    "jungle_slab", "acacia_slab", "cherry_slab", "dark_oak_slab", "pale_oak_slab", "mangrove_slab", "poplar_slab", "bamboo_slab",
    "bamboo_mosaic_slab", "stone_slab", "sandstone_slab", "cut_sandstone_slab", "petrified_oak_slab", "cobblestone_slab",
    "brick_slab", "stone_brick_slab", "mud_brick_slab", "nether_brick_slab", "quartz_slab", "red_sandstone_slab",
    "cut_red_sandstone_slab", "smooth_stone_slab", "purpur_slab", "white_concrete_slab", "orange_concrete_slab",
    "magenta_concrete_slab", "light_blue_concrete_slab", "yellow_concrete_slab", "lime_concrete_slab", "pink_concrete_slab",
    "gray_concrete_slab", "light_gray_concrete_slab", "cyan_concrete_slab", "purple_concrete_slab", "blue_concrete_slab",
    "brown_concrete_slab", "green_concrete_slab", "red_concrete_slab", "black_concrete_slab", "polished_granite_slab",
    "smooth_red_sandstone_slab", "mossy_stone_brick_slab", "polished_diorite_slab", "mossy_cobblestone_slab",
    "end_stone_brick_slab", "smooth_sandstone_slab", "smooth_quartz_slab", "granite_slab", "andesite_slab", "red_nether_brick_slab",
    "polished_andesite_slab", "diorite_slab", "crimson_slab", "warped_slab", "crimson_pressure_plate", "warped_pressure_plate",
    "crimson_button", "warped_button", "blackstone_slab", "polished_blackstone_brick_slab", "polished_blackstone_slab",
    "polished_blackstone_pressure_plate", "polished_blackstone_button", "tuff_slab", "polished_tuff_slab", "tuff_brick_slab",
    "sulfur_slab", "polished_sulfur_slab", "sulfur_brick_slab", "cinnabar_slab", "polished_cinnabar_slab", "cinnabar_brick_slab",
    "tinted_glass", "cut_copper_slab", "exposed_cut_copper_slab", "weathered_cut_copper_slab", "oxidized_cut_copper_slab",
    "waxed_cut_copper_slab", "waxed_exposed_cut_copper_slab", "waxed_weathered_cut_copper_slab", "waxed_oxidized_cut_copper_slab",
    "copper_grate", "exposed_copper_grate", "weathered_copper_grate", "oxidized_copper_grate", "waxed_copper_grate",
    "waxed_exposed_copper_grate", "waxed_weathered_copper_grate", "waxed_oxidized_copper_grate", "moss_carpet",
    "cobbled_deepslate_slab", "polished_deepslate_slab", "deepslate_tile_slab", "deepslate_brick_slab",
];

/// `NoRender`'s block entities: `EntityBlock` but no banner.
pub fn block_entity(_: &dyn ClientHost, id: &str) -> bool {
    any(BLOCK_ENTITIES, id)
}
const BLOCK_ENTITIES: &[&str] = &[
    "suspicious_sand", "suspicious_gravel", "dispenser", "moving_piston", "chiseled_bookshelf", "acacia_shelf", "bamboo_shelf",
    "birch_shelf", "cherry_shelf", "crimson_shelf", "dark_oak_shelf", "jungle_shelf", "mangrove_shelf", "oak_shelf",
    "pale_oak_shelf", "poplar_shelf", "spruce_shelf", "warped_shelf", "spawner", "creaking_heart", "chest", "furnace", "oak_sign",
    "spruce_sign", "birch_sign", "acacia_sign", "cherry_sign", "jungle_sign", "dark_oak_sign", "pale_oak_sign", "mangrove_sign",
    "poplar_sign", "bamboo_sign", "oak_wall_sign", "spruce_wall_sign", "birch_wall_sign", "acacia_wall_sign", "cherry_wall_sign",
    "jungle_wall_sign", "dark_oak_wall_sign", "pale_oak_wall_sign", "mangrove_wall_sign", "poplar_wall_sign", "bamboo_wall_sign",
    "oak_hanging_sign", "spruce_hanging_sign", "birch_hanging_sign", "acacia_hanging_sign", "cherry_hanging_sign",
    "jungle_hanging_sign", "dark_oak_hanging_sign", "pale_oak_hanging_sign", "crimson_hanging_sign", "warped_hanging_sign",
    "mangrove_hanging_sign", "poplar_hanging_sign", "bamboo_hanging_sign", "oak_wall_hanging_sign", "spruce_wall_hanging_sign",
    "birch_wall_hanging_sign", "acacia_wall_hanging_sign", "cherry_wall_hanging_sign", "jungle_wall_hanging_sign",
    "dark_oak_wall_hanging_sign", "pale_oak_wall_hanging_sign", "mangrove_wall_hanging_sign", "poplar_wall_hanging_sign",
    "crimson_wall_hanging_sign", "warped_wall_hanging_sign", "bamboo_wall_hanging_sign", "jukebox", "enchanting_table",
    "brewing_stand", "end_portal", "ender_chest", "command_block", "beacon", "skeleton_skull", "skeleton_wall_skull",
    "wither_skeleton_skull", "wither_skeleton_wall_skull", "zombie_head", "zombie_wall_head", "player_head", "player_wall_head",
    "creeper_head", "creeper_wall_head", "dragon_head", "dragon_wall_head", "piglin_head", "piglin_wall_head", "trapped_chest",
    "comparator", "daylight_detector", "hopper", "dropper", "end_gateway", "repeating_command_block", "chain_command_block",
    "shulker_box", "white_shulker_box", "orange_shulker_box", "magenta_shulker_box", "light_blue_shulker_box", "yellow_shulker_box",
    "lime_shulker_box", "pink_shulker_box", "gray_shulker_box", "light_gray_shulker_box", "cyan_shulker_box", "purple_shulker_box",
    "blue_shulker_box", "brown_shulker_box", "green_shulker_box", "red_shulker_box", "black_shulker_box", "conduit", "barrel",
    "smoker", "blast_furnace", "lectern", "bell", "campfire", "soul_campfire", "crimson_sign", "warped_sign", "crimson_wall_sign",
    "warped_wall_sign", "structure_block", "jigsaw", "test_block", "test_instance_block", "bee_nest", "beehive", "potent_sulfur",
    "sculk_sensor", "calibrated_sculk_sensor", "sculk_catalyst", "sculk_shrieker", "copper_chest", "exposed_copper_chest",
    "weathered_copper_chest", "oxidized_copper_chest", "waxed_copper_chest", "waxed_exposed_copper_chest",
    "waxed_weathered_copper_chest", "waxed_oxidized_copper_chest", "copper_golem_statue", "exposed_copper_golem_statue",
    "weathered_copper_golem_statue", "oxidized_copper_golem_statue", "waxed_copper_golem_statue",
    "waxed_exposed_copper_golem_statue", "waxed_weathered_copper_golem_statue", "waxed_oxidized_copper_golem_statue",
    "decorated_pot", "crafter", "trial_spawner", "vault",
];

/// `InfinityMiner.filterBlocks`
#[cfg(feature = "baritone")]
pub fn mineable(host: &dyn ClientHost, id: &str) -> bool {
    let speed = host.block_key(id).and_then(|b| host.block_state_default(b)).and_then(|s| host.block_states().destroy_speed(s));
    !any(&["air", "water", "lava"], id) && speed != Some(-1.0)
}
