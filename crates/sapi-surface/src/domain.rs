//! A rough grouping of hooks into SAPI's API domains, by name.

/// The SAPI domain a hook name (without the `hook:` prefix) most likely belongs to.
///
/// This is a naming heuristic for coverage reports, ordered so the first matching rule wins. It
/// never decides behaviour. A hook that no rule matches is `other`, and the report shows how many.
#[must_use]
pub fn hook_domain(name: &str) -> &'static str {
    const RULES: &[(&[&str], &str)] = &[
        (&["register_"], "registry"),
        (&["player_", "calculate_player", "can_player", "can_continue_sleeping", "sleep_finished", "respawn_position", "creative_slot", "food_level"], "player"),
        (&["living_", "armor_", "critical_hit", "hurt_enemy", "attack_entity", "sweep_attack", "on_entity_swing", "on_left_click_entity", "can_eat", "pickup_xp", "get_equipment_drop"], "living"),
        (&["right_click_", "left_click_", "use_on", "use_without_item", "target_hit", "on_item_use", "release_using", "on_use_tick", "on_block_placed_by", "may_place_on", "state_for_placement", "on_dropped_by_player"], "interaction"),
        (&["entity_", "entities_", "mob_", "animal_", "baby_", "creeper_", "enderman_", "ender_", "xp_", "exp_", "experience_orb", "vehicle_", "hanging_", "minecart_", "projectile_", "finalize_spawn", "potential_spawns", "spawn_change", "custom_spawner", "modify_custom_spawners", "raid_", "village_", "trade", "vault_", "firework_", "tnt_", "lightning_", "create_spawn_position", "armor_stand", "general_entity_tick", "falling_tick", "hears_projectile", "can_entity", "can_stick_to", "teleport_command"], "entity"),
        (&["recipe", "crafting", "crafter_", "furnace_", "brewing_", "potion_", "anvil_", "grindstone_", "smithing", "prepare_smithing", "enchant", "get_enchantment", "prepare_item", "campfire_", "compost_", "can_grindstone", "ingredient"], "crafting"),
        (&["loot_", "container_loot"], "loot"),
        (&["menu_", "container_", "contents_", "inventory_", "hopper_", "prepare_hopper", "can_fit_inside", "dispense", "clone_item_stack", "empty_contents", "contained_fluid"], "menu"),
        (&["fall_on", "bounce_", "friction", "update_shape", "collision", "rotate", "alter_ground", "wind_burst", "explosion_", "can_drop_from_explosion"], "physics"),
        (&["item_", "arrow_", "damage_item", "use_item", "use_duration", "use_animation", "items", "bucket_empty", "fill_bucket", "consume_effect", "can_equip", "on_equip", "on_dropped", "on_entity_item_update", "tool_modified", "can_perform_action", "default_components", "modify_default_components", "component_"], "item"),
        (&["block_", "blocks", "bonemeal", "perform_bonemeal", "is_bonemeal", "is_valid_bonemeal", "break_block", "remove_block", "neighbor_", "on_neighbor", "random_tick", "tick_block", "fluid_", "create_fluid", "rail_", "piston_", "crop_grow", "leaves_decay", "farmland_", "sponge_", "dragon_egg", "sculk_", "beacon_", "bell_", "analog_output", "has_analog", "adjacent_block", "affect_neighbors", "can_be_", "can_survive", "can_sustain", "is_fertile", "is_ladder", "is_slime", "is_sticky", "is_fire", "is_signal", "is_pathfindable", "should_check_weak", "should_redstone", "weak_changes", "connects_to", "light_emission", "fire_odds", "ignited_by", "on_caught_fire", "on_block_", "on_destroyed", "on_tree_grow", "moisture_change", "cauldron_", "can_harvest", "can_hydrated", "makes_", "smoke_source", "state_at_viewpoint", "stateful_block", "extract_block", "instantiate_block", "note_block", "on_state"], "block"),
        (&["screen", "gui_", "toast", "tooltip", "render_gui", "health_hud", "customize_chat", "customize_boss", "gather_", "add_attribute_tooltips", "component_hover", "highlight_tip", "panel_event", "custom_click_action", "build_creative", "debug_", "console_line"], "gui"),
        (&["render_", "camera_", "model", "shader", "texture", "sprite", "atlas", "fog", "compute_fov", "compute_fog", "zoom", "world_draw", "world_view", "bake_", "add_section", "arm_pose", "get_arm_pose", "create_skull", "emissive", "visuals", "flip_frame", "hand_drawn", "submit_custom", "standalone_models", "minimap", "effect_particle", "framerate_limit", "window_resize", "biome_colors", "default_block_state", "register_block_state"], "render"),
        (&["input_", "key_", "mouse_", "movement_input", "interaction_key", "chat_suggestion"], "input"),
        (&["client_packet", "payload", "packet", "host_send", "datapack_sync"], "network"),
        (&["sound", "music", "muffle", "play_", "viewed_level_sound", "note_block_play"], "audio"),
        (&["particle", "client_particles"], "particle"),
        (&["command", "chat", "tab_complete", "run_mod_command", "broadcast_message"], "command"),
        (&["config_", "setting_changed", "permissions_changed", "creator_mod", "whitelist_"], "config"),
        (&["data_", "datapack", "tags_updated", "resource_pack_status", "add_pack_finders", "add_client_reload", "add_server_reload", "map_decoration", "poi_", "extend_poi"], "data"),
        (&["level_", "world_", "chunk", "on_chunk", "weather", "thunder_", "time_skip", "client_chunk", "client_level", "dimension", "difficulty_changed", "portal_", "validate_tickets", "tick_target", "scheduled_task", "vanilla_game_event", "respawn_"], "world"),
        (&["server_", "client_", "game_", "mod_"], "lifecycle"),
    ];
    RULES
        .iter()
        .find(|(prefixes, _)| prefixes.iter().any(|p| name.starts_with(p)))
        .map_or("other", |(_, domain)| domain)
}

#[cfg(test)]
mod tests {
    use super::hook_domain;

    #[test]
    fn groups_by_prefix() {
        assert_eq!(hook_domain("player_jump"), "player");
        assert_eq!(hook_domain("living_death"), "living");
        assert_eq!(hook_domain("block_ignite"), "block");
        assert_eq!(hook_domain("client_chunk_load"), "world");
        assert_eq!(hook_domain("client_tick_pre"), "lifecycle");
        assert_eq!(hook_domain("screen_render_post"), "gui");
        assert_eq!(hook_domain("furnace_smelt"), "crafting");
        assert_eq!(hook_domain("right_click_block"), "interaction");
        assert_eq!(hook_domain("loot_table_load"), "loot");
        assert_eq!(hook_domain("explosion_start"), "physics");
        assert_eq!(hook_domain("config_loading"), "config");
    }

    #[test]
    fn register_rule_wins_over_later_rules() {
        assert_eq!(hook_domain("register_commands"), "registry");
    }

    #[test]
    fn unmatched_names_are_other() {
        assert_eq!(hook_domain("zzz_unknown"), "other");
    }
}
