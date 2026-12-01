# Starling v0.9.0 versus Sunrise: API surface comparison

Generated with `sapi-surface compare`. Counts only; the exports themselves are not committed.

| | Starling v0.9.0 | Sunrise |
| --- | --- | --- |
| Source | tag `v0.9.0`, commit `ff303502` | default branch, commit `fba938df` (checked out 2026-12-02) |
| Exporter | `horizon-stage surface` | `sunrise-stage surface` |
| Hooks | 739 | 780 |
| Host methods | 1,477 | 2,243 |
| Handle items | 1,698 | 3,517 |
| Types | 1,605 | 2,225 |
| Traits | 212 | 347 |

Sunrise's checkout is a moving branch, so its numbers will change. Re-run the tool against a pinned Sunrise build
before relying on any figure here.

## Comparison

Items are matched by id. "Identical" means the same contract hash. "Same signature, other metadata differs" means the
hash differs but the recorded Rust signature is equal.

| Kind | Identical | Same signature, other metadata differs | Changed | Only in Starling 0.9.0 | Only in Sunrise |
| --- | ---: | ---: | ---: | ---: | ---: |
| assoc | 6 | 0 | 1 | 2 | 11 |
| behaviour | 0 | 0 | 0 | 0 | 69 |
| capability | 1 | 0 | 0 | 23 | 11 |
| fn | 0 | 47 | 9 | 2 | 23 |
| handle | 0 | 1352 | 117 | 229 | 2048 |
| hook | 574 | 0 | 94 | 71 | 112 |
| hook_member | 2177 | 0 | 73 | 306 | 501 |
| macro | 2 | 0 | 0 | 2 | 2 |
| method | 0 | 1045 | 193 | 239 | 1005 |
| part | 6 | 0 | 0 | 0 | 0 |
| trait | 165 | 0 | 27 | 20 | 155 |
| type | 1352 | 0 | 51 | 202 | 822 |
| type_member | 4751 | 0 | 125 | 819 | 3411 |
| **all** | **9034** | **2444** | **690** | **1915** | **8170** |

## What it means for SAPI

- **Hooks are largely portable.** Of Starling's 739 hooks, 574 (78%) have the same id and the same contract in
  Sunrise. 94 exist in both with a different contract, and 71 have no counterpart by id. 112 hooks exist only in
  Sunrise. Some of the 71 may be renames or merges; this comparison matches by id and does not detect that.
- **Host methods are mostly callable the same way.** 1,045 of 1,477 (71%) have an equal signature, 193 changed
  signature, 239 are not in Sunrise by id. Sunrise has about 1,000 methods Starling lacks.
- **The hash is not enough on its own.** Every method, handle item and function differs in hash between the two
  exporters because of a metadata field (the WebAssembly-support flag) that one writes and the other omits. Comparing
  the signature as well avoids reporting all of them as changed. Hook, type and trait changes are real contract
  differences, not that field.
- **Same signature is not the same behaviour.** The export says what a mod can name, not what the game does when it
  is called. Behavioural differences need tests against each game.
- **Sunrise is the larger and still-growing API.** A neutral SAPI layer over the shared core, with capability gating
  for the rest, matches this data. Starling-only items (for example `mod_image`, `minimap`) get no Sunrise mapping
  unless an equivalent is found.

## Reproducing

```sh
horizon-stage surface <starling repo at v0.9.0> starling.json
sunrise-stage surface <sunrise repo at the chosen commit> sunrise.json
sapi-surface compare starling.json sunrise.json "Starling 0.9.0" Sunrise
```
