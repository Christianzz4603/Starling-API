//! SAPI backend adapter for Starling `v0.9.0`.
//!
//! A SAPI mod calls [`mod_entry!`] once at the crate root with an init function. The macro writes
//! the one `impl Hooks` that Starling's `#[mod_api::horizon_mod]` expects, subscribes the mod to
//! the lifecycle hooks SAPI covers, and forwards each of them to SAPI's event buses.
//!
//! This crate itself names no Starling type. The macro's expansion does, and it resolves `mod_api`
//! in the mod's own crate, which depends on the SDK that matches its exact game build.
//!
//! ```ignore
//! use sapi_starling::events::{lifecycle::LifecycleBuilder, Options};
//!
//! fn init(sapi: &mut LifecycleBuilder) {
//!     sapi.on_client_tick_start(Options::default(), |_| { /* every client tick */ });
//!     sapi.on_player_joined(Options::default(), |e| { /* e.name, e.player */ });
//! }
//!
//! sapi_starling::mod_entry!(init);
//! ```

pub use sapi_core as core;
pub use sapi_events as events;
pub use sapi_runtime::{
    client_tick_post, client_tick_pre, install, lifecycle, player_logged_in, player_logged_out,
    server_started, server_starting, server_stopping,
};

/// Writes the mod's one `impl Hooks` and wires Starling's hooks to SAPI's events.
///
/// `$init` is a function `fn(&mut LifecycleBuilder)`. It runs once, when Starling asks the mod to
/// register. Use it at the crate root of a native Starling mod that depends on `horizon-mod-api`.
///
/// Starling's `horizon_mod` attribute adds an undocumented function at the crate root, so a mod
/// crate that enables `missing_docs` needs `#![allow(missing_docs)]` there.
#[macro_export]
macro_rules! mod_entry {
    ($init:path) => {
        #[derive(Default)]
        struct SapiMod;

        #[::mod_api::horizon_mod]
        impl ::mod_api::Hooks for SapiMod {
            fn register(&self, _: &mut dyn ::mod_api::Registrar, _: &::mod_api::RegistrationContext) {
                let mut builder = $crate::events::lifecycle::LifecycleBuilder::new();
                $init(&mut builder);
                let _ = $crate::install(builder);
            }

            fn client_tick_pre(&self, _: &mut dyn ::mod_api::ClientHost, _: &mut ::mod_api::ClientTickPreEvent) {
                $crate::client_tick_pre();
            }

            fn client_tick_post(&self, _: &mut dyn ::mod_api::ClientHost, _: &mut ::mod_api::ClientTickPostEvent) {
                $crate::client_tick_post();
            }

            fn server_starting(&self, _: &mut dyn ::mod_api::ServerHost, event: &mut ::mod_api::ServerStartingEvent) {
                $crate::server_starting(event.dedicated);
            }

            fn server_started(&self, _: &mut dyn ::mod_api::ServerHost, event: &mut ::mod_api::ServerStartedEvent) {
                $crate::server_started(event.dedicated);
            }

            fn server_stopping(&self, _: &mut dyn ::mod_api::ServerHost, event: &mut ::mod_api::ServerStoppingEvent) {
                $crate::server_stopping(event.dedicated);
            }

            fn player_logged_in(&self, _: &mut dyn ::mod_api::ServerHost, event: &mut ::mod_api::PlayerLoggedInEvent<'_>) {
                $crate::player_logged_in(event.player, event.name);
            }

            fn player_logged_out(&self, _: &mut dyn ::mod_api::ServerHost, event: &mut ::mod_api::PlayerLoggedOutEvent<'_>) {
                $crate::player_logged_out(event.player, event.name);
            }
        }
    };
}
