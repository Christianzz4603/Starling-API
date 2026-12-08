//! Listening to Starling's native hooks: the hooks that pass the game's own types.
//!
//! A native hook is listed in [`mod_entry!`](crate::mod_entry) like any other. The macro then writes
//! a `sapi_hooks` module at the mod's crate root with, for each listed native hook, a marker type
//! (`sapi_hooks::BlockFade`) and the view a listener receives (`sapi_hooks::BlockFadeView`). The
//! view holds the game's host, one field per argument with the game's own type, and `cancelled` on a
//! cancel hook. A hook that is not listed has no marker, so listening to it does not compile.
//!
//! ```ignore
//! use sapi_starling::events::Options;
//!
//! fn init(_: &mut sapi_starling::events::lifecycle::LifecycleBuilder) {
//!     sapi_starling::native::install(|b| {
//!         b.on::<sapi_hooks::BlockFade>(Options::default(), |e| {
//!             // `e.from` and `e.to` are Starling's own `BlockState`.
//!             e.cancelled = true;
//!         });
//!     })
//!     .expect("native listeners are installed once");
//! }
//!
//! sapi_starling::mod_entry!(init, hooks: [block_fade]);
//! ```
//!
//! Listeners run highest priority first, then in the order they were added. A hook with no listener
//! costs a single `OnceLock` read.

pub use crate::inject::{install, InjectBuilder, InjectError};
