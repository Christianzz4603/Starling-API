# SAPI Phase 1: Starling v0.9.0 feasibility matrix

Status: Phase 1 research. No code has been written. Everything below was read from the Starling source at tag
`v0.9.0` (commit `ff303502`, `starling-client/starling`). Where a claim was not verified in source it is marked
**unverified**.

## 1. The finding that shapes the project

Starling v0.9.0 already ships a large, typed mod API. It is inherited from Horizon and is built around the same
ideas as Fabric API and NeoForge events:

- `crates/horizon-mod-vocab/src/hooks/` holds about **719 hook declaration files**. Each hook is a trait method
  tagged with `side`, `contract` and, where one exists, its NeoForge or Fabric counterpart, for example
  `client_tick_pre` is `neoforge = "ClientTickEvent.Pre"`, `fabric = "ClientTickEvents.START_CLIENT_TICK"`.
- A typed `Host` is split into about 40 files under `host/` (levels, players, entities, living, items, screens,
  draw, client_input, client_render, payloads, recipes, resources and more), with handles such as `LevelRef`,
  `LivingRef`, `EntityRef`.
- A `Registrar` and "Parts" under `parts/` register blocks, items, entities, fluids, effects, menus, particles,
  structures, biome modifiers, dimensions, key mappings, game rules, custom stats, payloads, recipe serializers
  and more.
- A mod manifest (`horizon-mod.toml`) with `[dependencies]` (required or optional, semver, dependency-ordered
  dispatch, `if_installed!`), shared by native and wasm mods.
- Two mod kinds: native Rust mods compiled on the player's machine against the prebuilt game, and sandboxed wasm
  mods. A signed SDK per game build, `cargo horizon-mod`, and the modding book in `docs/modding`.
- A "native route" (`[[native.mixin]]`, `[[native.loop]]`, `[[native.bridge]]`) for changing game code that no
  hook covers.

Consequence: a from-scratch SAPI that re-declares hooks would duplicate this, and would break the rule "never
implement fake APIs". The defensible scope for SAPI is a layer over `mod_api`, not a replacement:

1. an ergonomic facade crate (`starling_api::prelude`) that re-exports and organises what exists;
2. gap coverage, only where Phase 1b proves a real gap, implemented through the existing hook, Part or native
   route mechanisms;
3. SDK material: templates, examples, compatibility and migration guides, tests.

## 2. Two risks to settle before Phase 2

| Risk | Evidence | Why it matters |
| --- | --- | --- |
| Upstream is moving to a different mod API | Starling `README.md` on the default branch says the next Starling is built on Sunrise and that new mods should target Sunrise. Mods made for 0.9.0 keep working. | The v0.9.0 target is stable, but SAPI built on `mod_api` may be orphaned by the next release. Needs a decision from the project owner. |
| Licence differs by revision | `LICENSE` at `v0.9.0` is MIT. The default branch's latest commit changes it to PolyForm Shield with additional terms. | SAPI should pin v0.9.0 and its licence. Reading later revisions for reference carries different terms. |

Also: the Starling repository documents contributor rules (`CLAUDE.md`, "no compatibility paths", PR attribution).
Those govern PRs to Starling. They do not bind this repository, and SAPI makes no change to Starling.

## 3. Classification key

1. Already publicly accessible: a public `mod_api` item exists.
2. Internally available but not exposed: game code exists, no public item. Reachable only via the native route.
3. Available through existing hooks: a hook fires at the moment.
4. Requires Starling core integration: needs a change to Starling itself.
5. Currently unsupported.

Hook counts are file names in `hooks/` matched by keyword. They overlap between rows and are an indication
of coverage, not an exact count.

## 4. Matrix by requested category

| Category | Class | Verified evidence in v0.9.0 | Open questions for Phase 1b |
| --- | --- | --- | --- |
| Core and lifecycle | 1, 3 | `client_setup`, `client_stopping`, `server_starting/started/stopping/stopped`, `client_tick_pre/post`, `server_tick`, `game_shutting_down`; load phases in `concepts/load-phases.md` | None blocking |
| Events and callbacks | 1, 3 | The hook system itself, with priority and dependency-ordered dispatch | Whether a closure-style facade can avoid allocation on hot hooks |
| World and dimension | 1, 3 | `level_load/unload/tick_pre/post/save`, `world_border_*`, `weather_change`, `time_skip`; `Registrar` dimensions (`parts/dimensions.rs`); `host/levels.rs` has about 148 methods | Depth of dimension creation: verify against `parts/dimensions.rs` |
| Block and block state | 1, 3 | About 58 `block_*` hooks plus `break_block`, `neighbor_changed`, `random_tick`; `host/block_states.rs`, `host/block_entities.rs`, `host/world_edit.rs`; `parts/blocks.rs` | None blocking |
| Chunk and biome | 1, 3 | `chunk_load/unload/watch/ticket_level_updated`, `client_chunk_load`, `biome_colors`; `parts/biome_modifiers.rs`, `parts/biome_regions.rs` | Per-chunk data access surface |
| Player | 1, 3 | About 107 `player_*` hooks; `host/players.rs` has about 121 methods; `player_bots`, fake players | None blocking |
| Entity and AI | 1, 3 | About 58 `entity_*` and 29 `living_*` hooks; `entity/goals.rs`, `entity/behaviors.rs`, `entity/mobs.rs`; `parts/entities.rs` | How much of goal and brain control is a public surface |
| Item and inventory | 1, 3 | About 46 `item_*` hooks; `host/items.rs`; `item/containers.rs`, `item/storage.rs`, `item/transaction.rs`; item capabilities | None blocking |
| Rendering and HUD | 1, 3 | About 30 gui and render hooks: `gui_layer_draw/pre/post`, `render_frame_pre/post`, `render_gui_*`, `render_level_stage`, `register_gui_layers`, `register_entity_renderers`, `register_render_pipelines`; `host/draw.rs` | Limits of custom render pipelines on Android |
| GUI and screens | 1, 3 | About 23 `screen_*` hooks; `host/screens.rs`; `client/widgets.rs`; `menu_*` hooks | None blocking |
| Keyboard and mouse | 1, 3 | `input_key`, `mouse_button_pre/post`, `mouse_scrolling`, `key_mapping_pre`, `interaction_key_mapping_triggered`, key mapping registration via `parts/key_mappings.rs`; `host/client_input.rs` | Touch input on Android: unverified |
| Networking | 1, 3 | `client_packet`, `client_packet_send`, `host/network.rs` (`send_packet`, `send_chat`, `disconnect`), `host/payloads.rs` (`player_send_payload`, `send_payload_to_server`), `parts/payloads.rs`, `payload/registrar.rs` | Server mod-mismatch behaviour for payloads |
| Registry | 1 | `Registrar`, `parts/*`, `concepts/registry-keys.md`, namespace ownership per mod | None blocking |
| Resource and texture | 1, 3 | `host/resources.rs` (`resource`), `add_pack_finders`, `register_texture_atlases`, `register_runtime_sprites`, `texture_atlas_stitched`, `add_client_reload_listeners` | Runtime texture write path |
| Model and shader | 1, 3 | `register_model_loaders`, `bake_model_loader`, `register_item_models`, `register_block_state_models`, `model_baking_completed`; `shader_params` hook (values handed to shader packs); `horizon-shader-api` crate | Whether mods can define shaders, or only feed parameters: **unverified** |
| Audio and sound | 3 | About 9 hooks: `sound_events`, `sound_play`, `music`, `music_layers`, `muffle_sounds` and others | Registering new sound events: **unverified** |
| Particle | 1, 3 | `register_particle_providers`, `register_particle_groups`, `client_particles`; `client/particles.rs`, `parts/particles.rs` | None blocking |
| Physics and collision | 1, 3 | `entity_move`, `friction`, `bounce_restitution`, `item_after_vertical_collision`, `living_motion_values`; collision reads in `host/levels.rs`, `host/players.rs` and `how-to/client/camera-and-collision-reads.md` | Custom collision shapes for mod blocks |
| Raycasting | 1 | `host/client_view.rs:50 raycast`, `host/levels.rs:450 level_clip`, `host/levels.rs:724 level_ray_trace_entities`, `level_line_of_sight`, `living_has_line_of_sight` | None blocking |
| Command | 1, 3 | `register_commands`, `register_client_commands`, `command`, `tab_complete`; `command/` types; `parts/command_arguments.rs`, `parts/entity_selectors.rs` | None blocking |
| Configuration | 1 | `mod_configs`, `setting_changed`, `content/config_files.rs`, `content/mod_settings.rs`, `how-to/mod-settings.md` | None blocking |
| Serialization and persistent data | 1 | Attachments on entities and blocks (`concepts/attachments.md`), `content/attached_storage.rs`, `entity/player_data.rs`, `player_save_to_file/load_from_file` | None blocking |
| World generation | 1, 3 | `parts/biome_modifiers.rs`, `parts/biome_regions.rs`, `block_grow_feature`, `create_spawn_position`, `finalize_spawn`, `mob_spawn_checks`, `native_potential_spawns` | Feature and noise-settings registration: **unverified** |
| Structures | 1 | `Registrar::register_structure_type` with `StructureType` (own start and pieces, saved pieces loader) in `parts/structures.rs` | Piece API shape |
| Recipe and crafting | 1, 3 | About 34 hooks; `parts/crafting_recipes.rs`, `parts/recipe_serializers.rs`, `parts/recipe_books.rs`, `host/recipes.rs`; `crafting-recipe-kinds.md` | None blocking |
| Mod interoperability | 1 | Manifest `[dependencies]`, `LoadedMods`, published functions and statics, `if_installed!`, dependency-ordered dispatch, `dependency-overrides.toml` | Version negotiation between SAPI and `mod_api` |

## 5. What is genuinely unsupported or restricted

These come from the Starling docs, not from assumption.

- A mod cannot add a field to a game type (`[[native.state]]` is refused; use an attachment).
- Wasm mods cannot declare `[native]` tables, so they cannot use the native route.
- Native mods are pinned to one exact game build, and the loader checks the build id.
- Native code is unsandboxed and the player must trust it.
- The in-game catalog offers native mods on ARM64 only.
- Java mods are not loaded; content from them is ported on desktop only.

## 6. What this means for each SAPI engineering rule

- "Never fabricate": every row above cites a path. Rows marked unverified are not to be promised until read.
- "No fake APIs": SAPI will not wrap a hook in a function that does nothing. A facade function must call a real
  `mod_api` item.
- "No unnecessary forks": the native route and hooks cover SAPI's needs without touching Starling.
- Performance: Starling's contract keeps listener dispatch to subscribed mods only. A facade must not add a scan
  or allocation per event.

## 7. Proposed next step (Phase 1b, then Phase 2)

1. Close each **unverified** cell by reading the named files, and record exact public signatures.
2. Build and run the SDK against v0.9.0 once (`cargo horizon-mod new --template native`) to confirm that a
   native mod compiles on this machine and learn the real build time and size.
3. Decide with the project owner between: facade over `mod_api` (recommended), or a separate framework. Also
   decide how to treat the Sunrise transition.
4. Only then draft the Phase 2 workspace layout. The suggested 20-crate layout should be cut down to the crates
   that carry real code.
