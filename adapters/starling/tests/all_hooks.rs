#![allow(missing_docs)]
#![recursion_limit = "2048"]
//! Every hook SAPI generates compiles into an `impl Hooks` that the game's own SDK accepts.

include!(concat!(env!("OUT_DIR"), "/all_hooks.rs"));
