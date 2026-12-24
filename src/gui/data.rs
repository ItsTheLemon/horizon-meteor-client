//! What the pickers show and no host function gives.

/// `PacketUtils.getClientboundPackets()`: status, login, configuration and game, without the "minecraft:".
const CLIENTBOUND: &[&str] = &[
    "status_response", "pong_response", "login_disconnect", "hello", "login_finished", "login_compression", "custom_query",
    "cookie_request", "custom_payload", "disconnect", "finish_configuration", "keep_alive", "ping", "reset_chat", "registry_data",
    "resource_pack_pop", "resource_pack_push", "post_effects", "store_cookie", "transfer", "update_enabled_features",
    "update_tags", "select_known_packs", "custom_report_details", "server_links", "clear_dialog", "show_dialog",
    "code_of_conduct", "bundle_delimiter", "add_entity", "animate", "award_stats", "block_changed_ack", "block_destruction",
    "block_entity_data", "block_event", "block_update", "boss_event", "change_difficulty", "chunk_batch_finished",
    "chunk_batch_start", "chunks_biomes", "clear_titles", "command_suggestions", "commands", "container_close",
    "container_set_content", "container_set_data", "container_set_slot", "cooldown", "custom_chat_completions", "damage_event",
    "debug/block_value", "debug/chunk_value", "debug/entity_value", "debug/event", "debug_sample", "delete_chat",
    "disguised_chat", "entity_event", "entity_position_sync", "explode", "add_transient_block", "forget_level_chunk",
    "game_event", "game_rule_values", "game_test_highlight_pos", "mount_screen_open", "hurt_animation", "initialize_border",
    "level_chunk_with_light", "level_event", "level_particles", "light_update", "login", "low_disk_space_warning",
    "map_item_data", "merchant_offers", "move_entity_pos", "move_entity_pos_rot", "move_minecart_along_track", "move_entity_rot",
    "move_vehicle", "open_book", "open_screen", "open_sign_editor", "place_ghost_recipe", "player_abilities", "player_chat",
    "player_combat_end", "player_combat_enter", "player_combat_kill", "player_info_remove", "player_info_update",
    "player_look_at", "player_position", "player_rotation", "recipe_book_add", "recipe_book_remove", "recipe_book_settings",
    "remove_entities", "remove_mob_effect", "reset_score", "respawn", "rotate_head", "section_blocks_update",
    "select_advancements_tab", "server_data", "set_action_bar_text", "set_border_center", "set_border_lerp_size",
    "set_border_size", "set_border_warning_delay", "set_border_warning_distance", "set_camera", "set_chunk_cache_center",
    "set_chunk_cache_radius", "set_cursor_item", "set_default_spawn_position", "set_display_objective", "set_entity_data",
    "set_entity_link", "set_entity_motion", "set_equipment", "set_experience", "set_health", "set_held_slot", "set_objective",
    "set_passengers", "set_player_inventory", "set_player_team", "set_score", "set_simulation_distance", "set_subtitle_text",
    "set_time", "set_title_text", "set_titles_animation", "sound_entity", "sound", "start_configuration", "stop_sound",
    "swing_animation", "system_chat", "tab_list", "tag_query", "take_item_entity", "teleport_entity",
    "test_instance_block_status", "ticking_state", "ticking_step", "update_advancements", "update_attributes",
    "update_mob_effect", "update_recipes", "projectile_power", "waypoint",
];
const SERVERBOUND: &[&str] = &[
    "intention", "status_request", "ping_request", "hello", "key", "custom_query_answer", "login_acknowledged", "cookie_response",
    "client_information", "custom_payload", "finish_configuration", "keep_alive", "pong", "resource_pack", "select_known_packs",
    "custom_click_action", "accept_code_of_conduct", "accept_teleportation", "attack", "block_entity_tag_query",
    "bundle_item_selected", "change_difficulty", "change_game_mode", "chat_ack", "chat_command", "chat_command_signed", "chat",
    "chat_session_update", "chunk_batch_received", "client_command", "client_tick_end", "command_suggestion",
    "configuration_acknowledged", "container_button_click", "container_click", "container_close", "container_slot_state_changed",
    "debug_subscription_request", "edit_book", "entity_tag_query", "interact", "jigsaw_generate", "lock_difficulty",
    "move_player_pos", "move_player_pos_rot", "move_player_rot", "move_player_status_only", "move_vehicle", "paddle_boat",
    "pick_item_from_block", "pick_item_from_entity", "place_recipe", "player_abilities", "player_action", "player_command",
    "player_input", "player_loaded", "punch", "recipe_book_change_settings", "recipe_book_seen_recipe", "rename_item",
    "seen_advancements", "select_trade", "set_beacon", "set_carried_item", "set_command_block", "set_command_minecart",
    "set_creative_mode_slot", "set_game_rule", "set_jigsaw_block", "set_structure_block", "set_test_block", "sign_update",
    "spectator_action", "teleport_to_entity", "test_instance_block_action", "use_item_on", "use_item",
];

/// `PacketUtils.getPackets()`, each as its `PacketType.toString()`.
pub fn packets() -> Vec<String> {
    let way = |name: &'static str, list: &'static [&'static str]| list.iter().map(move |p| format!("{name}/minecraft:{p}"));
    way("clientbound", CLIENTBOUND).chain(way("serverbound", SERVERBOUND)).collect()
}

/// `MobEffect.getColor()`.
const EFFECT_COLORS: &[(&str, i32)] = &[
    ("speed", 3402751), ("slowness", 9154528), ("haste", 14270531), ("mining_fatigue", 4866583), ("strength", 16762624),
    ("instant_health", 16262179), ("instant_damage", 11101546), ("jump_boost", 16646020), ("nausea", 5578058),
    ("regeneration", 13458603), ("resistance", 9520880), ("fire_resistance", 16750848), ("water_breathing", 10017472),
    ("invisibility", 16185078), ("blindness", 2039587), ("night_vision", 12779366), ("hunger", 5797459), ("weakness", 4738376),
    ("poison", 8889187), ("wither", 7561558), ("health_boost", 16284963), ("absorption", 2445989), ("saturation", 16262179),
    ("glowing", 9740385), ("levitation", 13565951), ("luck", 5882118), ("unluck", 12624973), ("slow_falling", 15978425),
    ("conduit_power", 1950417), ("dolphins_grace", 8954814), ("bad_omen", 745784), ("hero_of_the_village", 4521796),
    ("darkness", 2696993), ("trial_omen", 1484454), ("raid_omen", 14565464), ("wind_charged", 12438015), ("weaving", 7891290),
    ("oozing", 10092451), ("infested", 9214860), ("breath_of_the_nautilus", 65518),
];
pub fn effect_color(id: &str) -> Option<i32> {
    let name = id.strip_prefix("minecraft:")?;
    EFFECT_COLORS.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

/// `MyPotion`: its potion, the name its item takes, and the first effect's ticks and amplifier.
pub struct Potion {
    pub value: &'static str,
    pub id: &'static str,
    pub name: &'static str,
    pub ticks: u32,
    pub amplifier: u32,
}
const fn p(value: &'static str, id: &'static str, name: &'static str, ticks: u32, amplifier: u32) -> Potion {
    Potion { value, id, name, ticks, amplifier }
}
pub const POTIONS: &[Potion] = &[
    p("Swiftness", "swiftness", "swiftness", 3600, 0),
    p("SwiftnessLong", "long_swiftness", "swiftness", 9600, 0),
    p("SwiftnessStrong", "strong_swiftness", "swiftness", 1800, 1),
    p("Slowness", "slowness", "slowness", 1800, 0),
    p("SlownessLong", "long_slowness", "slowness", 4800, 0),
    p("SlownessStrong", "strong_slowness", "slowness", 400, 3),
    p("JumpBoost", "leaping", "leaping", 3600, 0),
    p("JumpBoostLong", "long_leaping", "leaping", 9600, 0),
    p("JumpBoostStrong", "strong_leaping", "leaping", 1800, 1),
    p("Strength", "strength", "strength", 3600, 0),
    p("StrengthLong", "long_strength", "strength", 9600, 0),
    p("StrengthStrong", "strong_strength", "strength", 1800, 1),
    p("Healing", "healing", "healing", 1, 0),
    p("HealingStrong", "strong_healing", "healing", 1, 1),
    p("Harming", "harming", "harming", 1, 0),
    p("HarmingStrong", "strong_harming", "harming", 1, 1),
    p("Poison", "poison", "poison", 900, 0),
    p("PoisonLong", "long_poison", "poison", 1800, 0),
    p("PoisonStrong", "strong_poison", "poison", 432, 1),
    p("Regeneration", "regeneration", "regeneration", 900, 0),
    p("RegenerationLong", "long_regeneration", "regeneration", 1800, 0),
    p("RegenerationStrong", "strong_regeneration", "regeneration", 450, 1),
    p("FireResistance", "fire_resistance", "fire_resistance", 3600, 0),
    p("FireResistanceLong", "long_fire_resistance", "fire_resistance", 9600, 0),
    p("WaterBreathing", "water_breathing", "water_breathing", 3600, 0),
    p("WaterBreathingLong", "long_water_breathing", "water_breathing", 9600, 0),
    p("NightVision", "night_vision", "night_vision", 3600, 0),
    p("NightVisionLong", "long_night_vision", "night_vision", 9600, 0),
    p("Invisibility", "invisibility", "invisibility", 3600, 0),
    p("InvisibilityLong", "long_invisibility", "invisibility", 9600, 0),
    p("TurtleMaster", "turtle_master", "turtle_master", 400, 3),
    p("TurtleMasterLong", "long_turtle_master", "turtle_master", 800, 3),
    p("TurtleMasterStrong", "strong_turtle_master", "turtle_master", 400, 5),
    p("SlowFalling", "slow_falling", "slow_falling", 1800, 0),
    p("SlowFallingLong", "long_slow_falling", "slow_falling", 4800, 0),
    p("Weakness", "weakness", "weakness", 1800, 0),
    p("WeaknessLong", "long_weakness", "weakness", 4800, 0),
];
