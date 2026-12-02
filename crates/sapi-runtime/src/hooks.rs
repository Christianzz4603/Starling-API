//! The glue an adapter's `mod_entry!` calls for each hook both games expose identically.
//!
//! The code is generated at build time from `spec/portable-hooks.json`.
#![allow(clippy::too_many_arguments)]

include!(concat!(env!("OUT_DIR"), "/hooks.rs"));
