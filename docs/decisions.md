# Decisions record

Decisions made on the owner's instruction (2026-12-01: "choose what is legal and would not take SAPI down").
This is a record of engineering choices, not legal advice.

## D1. Name

Workspace crates are `sapi-*`; the public facade crate is `sapi`. The name is backend-neutral because SAPI targets
Starling now and Sunrise later. A thin `starling_api` re-export may be added if wanted.

## D2. Licence: MIT OR Apache-2.0

- SAPI's own code is dual-licensed `MIT OR Apache-2.0`, the usual Rust choice (`LICENSE-MIT`, `LICENSE-APACHE`).
- Starling at tag `v0.9.0` is MIT. Sunrise's licence (PolyForm Shield 1.0.0 with the Sunrise Additional Terms) states
  that mods, plugins and tools may be under any licence, paid or not, and restricts taking Sunrise code into a
  competing closed or monetised product.
- SAPI is a library for mods, not a game client, and so sits on the permitted side, provided the rules below hold.

## D3. Rules that keep SAPI clear of the games' licences and of Mojang's

1. **No game source in this repository.** No file copied from `starling-client/starling` (any revision after
   v0.9.0) or from `sunrise-org/sunrise`. SAPI depends on each game's SDK through the normal mod route.
2. **Names and signatures only.** Generated coverage reports and adapters may contain item names and signatures that
   a mod must name to use the API. They carry no function bodies and no prose copied from the games' docs.
3. **No Mojang material.** No game jars, assets, decompiled code or prepared resources. Nothing in `.local/`.
4. **Unofficial.** SAPI states it is unofficial, not affiliated with Mojang, Microsoft, Starling or Sunrise, and does
   not use their logos or services.
5. **Re-check on release.** Read `LICENSE` and `LICENSING.md` of each backend at the revision SAPI is released
   against, and record that revision.

## D4. Sunrise is designed in from the start

The architecture has a backend-neutral layer and per-game adapters from day one (see `architecture-draft.md`).
Starling v0.9.0 is the first adapter; Sunrise is the second.

## D5. Method

API coverage is computed from each build's own `surface.json` (produced by that game's `*-stage surface` tool),
not written by hand.
