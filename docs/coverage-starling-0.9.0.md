# Starling v0.9.0: API surface counts

Generated, not hand-written. Source: Starling tag `v0.9.0` (commit `ff303502`), surface export produced by the
game's own `horizon-stage surface` tool (schema 2, export hash `6f3edef9bbf5821b23da880eb6bcdee2`), summarised by
`sapi-surface summary`. This file holds counts only.

The export's own totals match: 739 hooks, 212 traits, 1,477 methods, 1,698 handle items, 58 functions, 4 macros,
1,605 types, 24 capabilities, 6 parts. The earlier estimate of "about 719 hook files" in `phase1-feasibility.md` is
superseded by these counts.

```
items: 14083

| Kind | Count |
| --- | ---: |
| assoc | 9 |
| capability | 24 |
| fn | 58 |
| handle | 1698 |
| hook | 739 |
| hook_member | 2556 |
| macro | 4 |
| method | 1477 |
| part | 6 |
| trait | 212 |
| type | 1605 |
| type_member | 5695 |
```

`hook_member` and `type_member` are a hook's arguments and a type's fields and variants.

## Hooks by domain and side

The domain is a naming heuristic (`hook_domain` in `sapi-surface`), not a statement about behaviour. Nine hooks match
no rule and are shown as `other`.

| Domain | server | client | both |
| --- | ---: | ---: | ---: |
| audio | 0 | 8 | 3 |
| block | 81 | 13 | 20 |
| command | 3 | 1 | 0 |
| config | 3 | 1 | 3 |
| crafting | 28 | 1 | 8 |
| data | 5 | 2 | 4 |
| entity | 83 | 1 | 5 |
| gui | 2 | 51 | 1 |
| input | 0 | 8 | 0 |
| interaction | 8 | 2 | 5 |
| item | 20 | 10 | 14 |
| lifecycle | 11 | 17 | 2 |
| living | 28 | 0 | 14 |
| loot | 5 | 0 | 0 |
| menu | 19 | 2 | 2 |
| network | 1 | 2 | 0 |
| other | 6 | 2 | 1 |
| physics | 12 | 0 | 2 |
| player | 97 | 2 | 6 |
| registry | 6 | 27 | 2 |
| render | 1 | 46 | 0 |
| world | 23 | 6 | 3 |

By side across all hooks: 442 server, 202 client, 95 both. By contract: 392 listen, 184 cancel, 111 collect,
52 replace.

## Reproducing

1. Check out Starling at `v0.9.0`.
2. Build and run the game's exporter: `cargo build --release -p horizon-mod-api-gen --bin horizon-stage`, then
   `horizon-stage surface <repo root> surface.json`.
3. `cargo run --release -p sapi-surface -- summary surface.json`.

The exporter output is not committed here. It contains the games' own documentation text.
