# SAPI draft architecture: one API, several game backends

Status: **draft for discussion**. No code yet. Facts come from reading `starling-client/starling` at `v0.9.0` and
`sunrise-org/sunrise` (default branch, shallow clone, 2026-12-01). Counts are file counts and are indicative.

## 1. Goal

SAPI is a broad, general-purpose Rust API for Minecraft-in-Rust mods, not a helper for one mod. It supports Starling
v0.9.0 now and Sunrise next, so a mod written against SAPI does not have to be rewritten when the host game moves.

## 2. What the two games share and where they diverge

Starling v0.9.0 and Sunrise come from the same codebase (Horizon). The mod API has the same shape in both: hooks, a
typed `Host` with handles, a `Registrar` with Parts, a manifest with `[dependencies]`, native and wasm mods, a signed
per-build SDK, and an exact-build pin for native mods. Names differ:

| | Starling v0.9.0 | Sunrise |
| --- | --- | --- |
| API crate | `horizon-mod-api`, `horizon-mod-vocab` | `sunrise-mod-api`, `sunrise-mod-vocab` |
| Manifest | `horizon-mod.toml` (`api = "0.2"`) | `sunrise-mod.toml` |
| Tool | `cargo horizon-mod` | `cargo sunrise-mod` |
| Entry attribute | `#[mod_api::horizon_mod]` | `#[mod_api::sunrise_mod]` |
| Hook declaration files | about 719 | about 768 |
| Host area files | 42 | 98 |

They have already diverged in behaviour, not only in names:

- Starling has `ClientRenderClientHost::mod_image`, one shared 1024 x 1024 image slot. Sunrise removed it and
  added `create_dynamic_texture`, `update_dynamic_texture`, `free_dynamic_texture` and `dynamic_texture_budget`
  (up to 16 images and 4 MiB per mod).
- Starling has a `minimap` hook. Sunrise has a change record named `minimap-hook-removed`.
- By file name, about 68 of Starling's hook files have no same-named file in Sunrise, and about 117 Sunrise hook
  files are new. Some of those are renames or merges rather than removals. The exact mapping is not yet done.

Sunrise keeps a machine-readable change log: `crates/sunrise-mod-vocab/changes/` holds 881 change records, 752 of
them with a `migrate` instruction. It also has a stated versioning policy (`docs/api/stability.md`: per-API versions,
experimental, preview and stable levels, deprecation windows). Both SDKs publish a `surface.json` describing the API
surface of that build.

Consequence: a portability layer is worth building, and its mappings can be generated from `surface.json` and the
change records instead of written by hand.

## 3. Layers

```
mod code  ->  sapi (public facade)  ->  sapi-backend-starling  ->  horizon mod_api (v0.9.0 SDK)
                                   \->  sapi-backend-sunrise   ->  sunrise mod_api (a pinned build's SDK)
```

1. **`sapi-*` domain crates (backend-neutral).** Rust-idiomatic types and traits per domain (events, world, player,
   entity, item, render, gui, input, network, registry, resource, audio, particles, physics, command, data,
   lifecycle, compat). They contain no game calls.
2. **Backend adapters (`sapi-backend-starling`, `sapi-backend-sunrise`).** Thin. Each is compiled against that
   game's SDK and forwards to real `mod_api` items. An adapter implements only what its backend really has.
3. **Backend-independent logic (`sapi-util-*`).** Pure Rust that needs no game: terrain-change feed merging,
   tile and region caches, image composition, serialization helpers. Unit-testable on a normal machine.
4. **Coverage tooling.** A generator reads each backend's `surface.json` and produces the per-domain coverage
   matrix, so the claim "covered" is computed, never hand-written.

### No fake APIs, with capability gating

If a backend lacks a feature, SAPI does not stub it. Features that differ are separate traits (for example
`DynamicImages`), and a backend implements one only if it supports it. A mod chooses between requiring the trait at
compile time or checking a `Capabilities` value at run time. Where the two games do the same thing differently
(`mod_image` versus dynamic textures), the neutral trait exposes the common behaviour and each adapter maps it.

## 4. Constraints that cannot be hidden

- Native mods are pinned to one exact game build, and the loader checks the build id. So SAPI cannot ship one
  binary for both games. It is distributed as source crates, selected by a cargo feature per backend, and rebuilt per
  SDK. A SAPI release says which Starling and Sunrise builds it was checked against.
- Wasm mods link by interface and cannot use the native route. Whatever SAPI offers must say which targets it works on.
- Each backend's manifest, tool and attribute differ, so SAPI's template generates the right project files per backend.
- Starling says its next release is built on Sunrise and that mods for 0.9.0 keep working. Starling support is
  therefore a fixed target (v0.9.0) and Sunrise is the moving one.

## 5. Licensing notes (read the source licences before copying anything)

- Starling at `v0.9.0` is MIT. Starling's newer commits and Sunrise use PolyForm Shield with additional terms.
- Sunrise's FAQ says mods, plugins and tools may be under any licence, paid or not. Its restriction is on taking
  Sunrise's code into a competing closed or monetised product.
- SAPI should therefore depend on the SDK crates through the normal mod route and reference API names, and must not
  copy game source into this repository. Confirm the exact terms in `LICENSE` and `LICENSING.md` before release.

## 6. Scope realism

"Almost everything" is on the order of 700 or more hooks and about 40 to 100 host areas per backend. Hand-wrapping
all of them would be slow and would drift. Proposal:

1. **Generated 1:1 re-exports** for surfaces that are identical in both backends, driven by `surface.json`.
2. **Hand-designed portable facades** where the backends differ, where ergonomics matter (event registration,
   registries, commands, config) or where the use case needs a layer (terrain feed, map tiles).
3. A published **gap list** per backend: things a mod author wants that neither game exposes, which feeds upstream
   issues instead of being faked.

## 7. Open decisions

1. Crate and namespace name: `starling_api` (as in the original brief) or a backend-neutral `sapi`.
2. SAPI's own licence.
3. Where Sunrise sits in the schedule: design for it from the start (recommended), or add it after Starling works.
4. First domains to implement. Suggested: events and lifecycle, registry, config and data, then client drawing and
   dynamic images, then world reads.

## 8. Next steps

1. Close the **unverified** cells of `phase1-feasibility.md`.
2. Build the generator that reads `surface.json` and writes the coverage matrix for both backends.
3. Build one native test mod against Starling v0.9.0 and one against a pinned Sunrise build, to prove the toolchain
   works on this machine and measure build size and time.
4. Implement `sapi-core` and `sapi-events` end to end, with tests, before widening.
