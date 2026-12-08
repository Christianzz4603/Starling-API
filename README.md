# Starling-API
## Currently In development with Claude 😁 ##

**SAPI** is a broad, backend-neutral Rust API layer for Minecraft-in-Rust mods. It targets
[Starling](https://github.com/starling-client/starling) v0.9.0 first and [Sunrise](https://github.com/sunrise-org/sunrise)
next. It is unofficial and not affiliated with Mojang, Microsoft, Starling or Sunrise.

## Status

Early code. What exists and is tested:

- `sapi-events`: event buses with priorities and cancellation; dispatch takes no lock and allocates nothing.
- `sapi-runtime` and the two adapters (`adapters/starling`, `adapters/sunrise`): `mod_entry!` writes a mod's one
  `impl Hooks` for exactly the hooks the mod lists and forwards them to SAPI events.
- 7 lifecycle hooks written by hand and **189 more hooks generated** from `spec/portable-hooks.json`, the hooks both games
  export identically with plain-value arguments. Block positions, entity and player references, hands and dimensions are carried as
  SAPI's own types (`BlockPos`, `EntityId`, `PlayerId`, `Hand`, `Dimension`). See [docs/portable-hooks.md](docs/portable-hooks.md) for the list and for
  why the rest are not covered yet.
- `sapi-core` also holds `Identifier` (`namespace:path` names). Four more backend-neutral crates, each tested and none connected to a
  game yet (connecting them needs a built game SDK): `sapi-registry` (frozen registries keyed by `Identifier`), `sapi-commands`
  (command trees with typed arguments and permission levels), `sapi-network` (packet codec and channel router in Minecraft's wire
  format) and `sapi-config` (typed settings with defaults, limits and a forgiving text loader).
- **389 native hooks** for Starling (`spec/starling-native-hooks.json`): hooks that pass the game's own types (block states, item
  stacks, screens). 306 listen or cancel; 70 **collect** (the listener fills a list or value the game reads back) and 13 **replace**
  (the listener sets `answer: Option<T>`, which is the game method's return). A mod lists a hook in `mod_entry!` and registers a
  closure with `sapi_starling::native::install`; the listener sees Starling's own types, and an unlisted hook is a compile error. A mod
  that lists all 389 compiles as a real `Hooks` impl against the Starling v0.9.0 SDK. **No hook has been fired by a running game.**
  Starling only; Sunrise has no native hooks yet. See [docs/native-hooks.md](docs/native-hooks.md).
- `sapi-surface`: reads the games' API exports and computes the coverage numbers and the spec.
- Injection points: Starling can also listen at engine functions the game does not name as hooks (5,556 in v0.9.0).
  `sapi-surface` reads a build's `points.json`, groups the points by domain, checks a mod's requests by Starling's own
  rules and writes the `[[inject]]` rows. `sapi-surface inject-glue` and `sapi_starling::inject` route head and return points to SAPI events
  (compiled against Starling's real point types, **not yet run inside a game**; `replace` is not offered). `mixin-report` does the same for the functions a native mod can change from inside (13,073 in v0.9.0). See
  [docs/injection.md](docs/injection.md), [docs/inject-points.md](docs/inject-points.md) and [docs/mixin-targets.md](docs/mixin-targets.md).

Not there yet: 144 hooks the game registers through its parts (a block, an entity, an item) rather than its `Hooks` trait, 10 hooks
with a host or method shape not handled yet, `replace` at injection points, world and host access, a render API, UI, Sunrise parity for
injection and native hooks, and connecting the registry, command, network and config crates to a game. SAPI has not been run in a game
and is not ready to test. Gaps are tracked in the coverage docs, not claimed.

## Using it

```rust
use sapi_starling::events::{lifecycle::LifecycleBuilder, Options};

fn init(sapi: &mut LifecycleBuilder) {
    sapi.on_client_tick_start(Options::default(), |_| { /* every client tick */ });
    sapi.hooks.on_animal_tame(Options::default(), |e| {
        if e.input.kind == "minecraft:wolf" { e.cancelled = true; }
    });
}

sapi_starling::mod_entry!(init, hooks: [client_tick_pre, animal_tame]);
```

The `hooks: [...]` list is opt-in because the game decides what a mod hears when the mod is built. Registering a listener
for a hook that is not listed is refused at load, with the hook's name. A long list needs `#![recursion_limit = "..."]`,
and a crate with `missing_docs` needs `#![allow(missing_docs)]` because the game's attribute adds an undocumented function.

## Building and testing

```text
cargo test                                  # the backend-neutral crates
cd adapters/starling && cargo test          # against the real Starling v0.9.0 SDK (fetched by git tag)
cd adapters/sunrise  && cargo test          # against the pinned Sunrise revision
```

The adapters are outside the main workspace so a normal `cargo test` does not fetch the game SDKs.

The generated code is not committed. `build.rs` in each crate writes it from `spec/portable-hooks.json` (and, for Starling,
`spec/starling-native-hooks.json`). To regenerate the
spec and `docs/portable-hooks.md` from two API exports:

```text
cargo run -p sapi-surface -- gen-spec STARLING.json SUNRISE.json . "Starling v0.9.0" "Sunrise (fba938df)"
```

| Document | What it is |
| --- | --- |
| [docs/injection.md](docs/injection.md) | Injection points: what the game provides, what SAPI does, what is missing |
| [docs/inject-points.md](docs/inject-points.md) | The 5,556 injection points of v0.9.0 by domain |
| [docs/mixin-targets.md](docs/mixin-targets.md) | The 13,073 functions of v0.9.0 that can take a mixin, and where the limit is |
| [docs/portable-hooks.md](docs/portable-hooks.md) | The generated hooks and why others are not offered yet |
| [docs/native-hooks.md](docs/native-hooks.md) | The 389 hooks offered with Starling's own types |
| [docs/coverage-starling-0.9.0.md](docs/coverage-starling-0.9.0.md) | Coverage of Starling v0.9.0 by domain |
| [docs/starling-vs-sunrise.md](docs/starling-vs-sunrise.md) | How the two games' APIs compare |
| [docs/phase1-feasibility.md](docs/phase1-feasibility.md) | What Starling v0.9.0 already exposes, by category |
| [docs/world-map-feasibility.md](docs/world-map-feasibility.md) | What a world-map mod needs, checked against v0.9.0 |
| [docs/architecture-draft.md](docs/architecture-draft.md) | Draft multi-backend design |
| [docs/decisions.md](docs/decisions.md) | Decisions record: name, licence, rules |

Licence: `MIT OR Apache-2.0`, see `LICENSE-MIT` and `LICENSE-APACHE`.
