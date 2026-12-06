//! Reads the API surface export (`surface.json`) of a game build and compares two builds.
//!
//! A game build's SDK describes everything a mod can name as a list of *items*, each with an
//! `id` (for example `hook:client_tick_pre`) and a `hash` of its contract. Two builds expose the
//! same contract for an item exactly when the id and the hash are both equal. That is the whole
//! basis of SAPI's coverage numbers: they are computed from the exports, never written by hand.
//!
//! This crate reads only the `id`, `hash`, `side`, `contract`, `signature` and `arguments` fields.
//! It carries no game code and no documentation text from the exports.

mod compare;
mod domain;
pub mod generate;
pub mod inject;
pub mod mixin;
pub mod native;
pub mod portable;
mod surface;

pub use compare::{compare, Comparison, KindCounts};
pub use domain::hook_domain;
pub use surface::{Item, Surface, SurfaceError};
