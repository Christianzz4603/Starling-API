# Injection points

Starling lets a mod listen at **any engine function the game's staging pass admits**, not only at the 739 hooks
the game names. Fabric API works the same way: it patches the game, and the patch fires an event.

## What the game provides (checked against the Starling v0.9.0 source)

- `horizon-stage` reads the game's source and writes `points.json`, one entry per engine function. For v0.9.0 it
  finds 11,914 functions; 5,556 take an API listener. [inject-points.md](inject-points.md) breaks them down by
  domain and by why the rest are refused.
- A mod listens at one with an `[[inject]]` row in `horizon-mod.toml`: `id`, `at` (the function), `kind`
  (`head`, `return` or `replace`) and `with` (the mod's listener function). It works for native and wasm mods.
- `[[native.mixin]]` rows reach inside a function body. They are native only and tied to one exact build.

## What SAPI does today

`sapi-surface` reads a build's `points.json` and:

| Command | Does |
| --- | --- |
| `inject-report POINTS.json NAME` | Writes the coverage report, with counts computed from the catalog |
| `inject-list POINTS.json DOMAIN` | Lists the listenable points in a domain (`render`, `world`, `ui`, `mobs`, `behaviors`, `performance`, ...) |
| `inject-rows POINTS.json NAME[:head\|return\|replace]...` | Checks each request by Starling's own rules and prints the `[[inject]]` rows |

The checks refuse an unknown point, a point the API refuses, a `return` listener where the function has no place
after its body, and a `replace` whose return value the API cannot carry. Rows carry no `hash`, so they follow the
catalog of the build the mod is compiled against, as Starling documents for an absent pin.

## What is not done

- **Listener glue.** The listener functions take `mod_points::<Name>Args`, which only exists after the game's SDK
  is staged and built. That takes hours and has not been run here, so SAPI does not yet generate or compile
  listeners, and nothing routes a point to a SAPI event yet. The rows are verified against `points.json`; the
  listeners are not verified against a compiled SDK.
- **Domains are a heuristic** on the module name, for finding points. They never decide behaviour.
- **Refused points.** 6,358 functions are refused, mostly because a parameter or receiver has no API type or
  handle yet. That needs changes in the game, not in SAPI.
- **Per game and per build.** A catalog belongs to one exact game build. Sunrise has its own.

## Regenerating

```text
horizon-stage STAGED_COPY_ABSOLUTE_PATH points.json internals.json COMMIT
cargo run -p sapi-surface -- inject-report points.json "Starling v0.9.0" > docs/inject-points.md
```

`horizon-stage` rewrites the tree it is given: run it on a copy, with an absolute path.
