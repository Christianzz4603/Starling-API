# What a Xaero-style world map needs, checked against Starling v0.9.0

Source: `starling-client/starling` at tag `v0.9.0`, `crates/horizon-mod-vocab/src`. Items marked **unverified** were not
read to the end. This note is the motivating use case for SAPI: find what a world-map mod cannot do today.

## Summary

Most of a world map is possible on v0.9.0 through the existing `mod_api`. The earlier conclusion that it is not
possible does not hold for this version. The real limits are about throughput and a few missing conveniences, not
absent hooks.

## What exists

| Need | v0.9.0 surface |
| --- | --- |
| Know when terrain arrives or leaves (remote server) | `client_chunk_load`, `client_chunk_unload`: fire after the column is in the level, blocks readable through `ClientHost`; unload also fires on dimension change and leaving the server |
| Know when terrain arrives (singleplayer) | The server's `chunk_load` and `chunk_unload` hooks. The client hooks do not fire for an integrated world's own chunks |
| Read terrain | `level_block_state`, `level_loaded_chunks`, `level_client_biome`, `level_brightness`, `level_height`; `client_surface_heights(columns, heightmap)` reads up to 65,536 columns per call |
| Block colour | `block_state_map_color` (vanilla map palette id), `block_tint_color` (biome-blended tint at a position), `block_sprites` and `texture_sprites` (what each face draws) |
| Draw a map | `mod_image(width, height, rgba)` uploads an RGBA image into a reserved HUD atlas slot (1024 x 1024), drawn with `sprite`; also `fill`, `quad`, `text`, `gui_paint`, and `project` for world-to-screen markers |
| Full-screen map UI | A mod-owned screen over the world, with `screen_render_post`, mouse click, drag and scroll hooks, and key hooks; escape closes it |
| HUD minimap | `gui_layer_draw` with `register_gui_layers`; a built-in `minimap` hook exists that only sets corner, size, zoom, rotation and shape |
| Keys, settings | Key mapping registration, `setting` and `set_setting`, `config_files`, `data_files` |
| Per-world storage | `world_dir()`, `instance_dir()`, `data_files()` |
| Entities and waypoints | `host/entities.rs`, `host/players.rs`, world draw `lines` and `quads` |

## Real limits

1. **One shared image slot.** `mod_image` is a single 1024 x 1024 slot (4 MiB), reserved while a native mod is loaded, and
   every upload is a texture patch. It must be sent when the image changes, not every frame. A large explored map has
   to be composed on the CPU into the visible viewport and uploaded on pan or zoom. Cost on low-end Android is
   **unverified**.
2. **Two chunk event paths.** Remote clients get `client_chunk_*`; singleplayer gets server-side `chunk_*`, which run on
   the server thread. A map mod must handle both and move data between threads itself. A unified, thread-safe
   "terrain changed" feed is a legitimate SAPI feature.
3. **Persistent explored data.** Xaero keeps explored terrain after chunks unload. That needs file storage through
   `data_files` or `world_dir`. Size limits, async I/O and format helpers: **unverified**.
4. **Block colour fidelity.** The map palette plus tint is available. Per-block averaged texture colour needs pixel
   reads of a sprite: **unverified**; may be absent.
5. **Touch and controller.** The mod-screen note says a gamepad cannot click on a mod screen. Touch input: **unverified**.
6. **Distribution.** Native mods are pinned to one game build, and the in-game catalog offers native mods on ARM64.

## What SAPI should provide for this

Each item is built only on the surfaces above, never as a stub:

- a terrain-change feed that merges `client_chunk_*` and server `chunk_*` into one ordered event stream;
- a tile cache that turns `client_surface_heights`, `level_block_state`, map colour and tint into region tiles;
- a viewport compositor that fills the 1024 x 1024 `mod_image` slot, with change tracking so uploads happen only on
  change;
- a per-world region store on `world_dir`/`data_files`.

The world map mod itself stays a separate project and is written from scratch.
