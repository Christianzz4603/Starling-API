//! SAPI backend adapter for Starling `v0.9.0`.
//!
//! A SAPI mod calls [`mod_entry!`] once at the crate root with an init function and the list of
//! hooks it listens to. The macro writes the one `impl Hooks` that Starling's `#[mod_api::horizon_mod]`
//! expects, with a method for exactly the hooks listed, and forwards each of them to SAPI's events.
//!
//! Hooks that pass the game's own types (block states, item stacks, screens) are offered natively,
//! with those types; see [`native`] and `docs/native-hooks.md`.
//!
//! The list matters: Starling decides what a mod hears when the mod is built, so only the listed hooks
//! cost anything while the game runs. Registering a listener for a hook that is not listed is
//! refused when the mod loads, with a message naming the hook.
//!
//! This crate itself names no Starling type. The macro's expansion does, and it resolves `mod_api`
//! in the mod's own crate, which depends on the SDK that matches its exact game build.
//!
//! ```ignore
//! use sapi_starling::events::{lifecycle::LifecycleBuilder, Options};
//!
//! fn init(sapi: &mut LifecycleBuilder) {
//!     sapi.on_client_tick_start(Options::default(), |_| { /* every client tick */ });
//!     sapi.hooks.on_animal_tame(Options::default(), |e| {
//!         if e.input.kind == "minecraft:wolf" { e.cancelled = true; }
//!     });
//! }
//!
//! sapi_starling::mod_entry!(init, hooks: [client_tick_pre, animal_tame]);
//! ```

pub mod inject;
pub mod native;

include!(concat!(env!("OUT_DIR"), "/hook_macros.rs"));

pub use sapi_core as core;
pub use sapi_events as events;
pub use sapi_runtime::{
    client_tick_post, client_tick_pre, hooks, install, lifecycle, player_logged_in,
    player_logged_out, server_started, server_starting, server_stopping, InstallError,
};

/// Writes the mod's one `impl Hooks` and wires Starling's hooks to SAPI's events.
///
/// `$init` is a function `fn(&mut LifecycleBuilder)`. It runs once, when Starling asks the mod to
/// register. `hooks: [...]` lists the Starling hooks the mod listens to, by the game's own names
/// (`client_tick_pre`, `player_logged_in`, and the hooks in `docs/portable-hooks.md`); with no
/// list the mod listens to nothing. Use it at the crate root of a native Starling mod that depends
/// on `horizon-mod-api`.
///
/// Starling's `horizon_mod` attribute adds an undocumented function at the crate root, so a mod crate
/// that enables `missing_docs` needs `#![allow(missing_docs)]` there. A long list needs
/// `#![recursion_limit = "..."]` (each listed hook takes one level).
#[macro_export]
macro_rules! mod_entry {
    ($init:path) => {
        $crate::mod_entry!($init, hooks: []);
    };
    ($init:path, hooks: [$($hook:ident),* $(,)?]) => {
        $crate::__sapi_mod! { @acc $init; [] [] [] $($hook)* }
    };
}
