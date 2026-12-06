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
| `inject-glue POINTS.json NAME[:head\|return]...` | Prints the `sapi_starling::inject_point!` calls for the same requests (see Listener glue) |

The checks refuse an unknown point, a point the API refuses, a `return` listener where the function has no place
after its body, and a `replace` whose return value the API cannot carry. Rows carry no `hash`, so they follow the
catalog of the build the mod is compiled against, as Starling documents for an absent pin.

## Mixin targets: the deeper layer

A `[[native.mixin]]` row changes one game function from inside: its start, its return value, one call in its body,
or the whole body (`OVERWRITE`, one mod per function). [mixin-targets.md](mixin-targets.md) lists, computed from the
game's `internals.json`, how many functions can take one by Starling's documented rules: 13,073 of 15,583 in
v0.9.0, 5,556 of them also with a listener point.

`sapi-surface` adds `mixin-report` and `mixin-list`. The rules are applied to the signature text, so a body that
declares a `static` or uses a location macro, or an `#[inline(always)]` function, is only caught by the game's own
build, which names the function.

**Where the limit is.** Only functions in the game crate (`horizon_client`) take a mixin freely. A function in a
crate below it needs the game's `#[replaceable]` marker, and v0.9.0 marks 44. The render crate
(`horizon_client_render`: the mesher, `gfx`, particles, camera, fog) has 902 functions and 18 are marked; the
client library has 681 and 20 are marked. A mod that wants to change meshing or chunk streaming cannot, until
Starling marks those functions. That is a change in the game's source, not something SAPI can add from outside.

## Listener glue

The game calls a listener as a plain function, with no place to hold a closure. SAPI bridges that in the Starling
adapter (`sapi_starling::inject`):

1. `sapi-surface inject-glue POINTS.json NAME[:head|return]...` writes one `sapi_starling::inject_point!` call per
   request. Include the output at the root of the mod crate. Each call writes the listener function the matching
   `[[inject]]` row names, a marker type for the point, and an event bus for it.
2. The mod registers ordinary closures with `sapi_starling::inject::install(|b| b.on::<TickBlockEntitiesHead>(...))`.
   A point whose marker was not generated does not exist, so asking for an unlisted point is a compile error.
3. A listener gets `Injected { host, args }`. `args` is the game's own record (`mod_points::<Name>Args`), so a
   listener sets `args.cancel` or `args.result` and changes argument fields directly. The `host` is the kind the
   point takes: a `HostSide`, a `&dyn Host`, or `()` where the point takes none.

`replace` is not offered: a replace listener must return the function's outcome, which an event shared by several
listeners cannot. Use `head` or `return`, or a `[[native.mixin]]` for a single owner.

**How it was checked.** The staged v0.9.0 tree's `horizon-mod-points` was built (about 5 minutes), and a probe
crate (`adapters/starling/probes/injection`) includes generated glue for five points covering all three host
kinds, builds the game's own listener constructors from the generated functions, registers closures through
`install`, and calls a generated listener on a real record. The first attempt did not compile: a `HostSide` cannot
be shortened to the record's lifetime, so the `both` listener reborrows the host it holds. To repeat it, copy
`Cargo.toml.template` to `Cargo.toml`, replace `STAGE` with the staged tree's absolute path, and run `cargo test`.

Each point costs one marker, one listener function and one static, so a mod lists only the points it uses.

## What is not done

- **Not run inside the game.** The glue above compiles against Starling's real point types and its listener
  functions have exactly the types the game's constructors take, but no listener has been run by a game, and the
  native build step that turns a mod's rows into a loadable mod has not been run here.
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
