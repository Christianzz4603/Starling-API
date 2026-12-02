//! Events for the hooks both games expose identically.
//!
//! Each hook has a marker type (the event), an `Input` with the arguments the game hands over,
//! and a `View`, which is what a listener receives: `input` to read, any answer places to write,
//! and `cancelled` on a cancellable hook. Changing a value inside `input` is not possible, because
//! the game does not read it back.
//!
//! The code is generated at build time from `spec/portable-hooks.json`; `docs/portable-hooks.md`
//! lists the hooks.
#![allow(clippy::too_many_arguments)]

include!(concat!(env!("OUT_DIR"), "/hooks.rs"));
