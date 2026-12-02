//! The backend-neutral half of a SAPI mod's entry point.
//!
//! It holds the mod's frozen lifecycle buses and one function per hook. A backend adapter's
//! `mod_entry!` macro calls these from the game's own hook methods, so Starling and Sunrise share
//! this code and differ only in the names the macro expands to.

use sapi_core::PlayerId;
use sapi_events::lifecycle::{
    Lifecycle, LifecycleBuilder, PlayerConnectionView, ServerLifecycleView, TickView,
};
use std::sync::OnceLock;

static LIFECYCLE: OnceLock<Lifecycle> = OnceLock::new();

/// Freezes `builder` and installs it as this mod's lifecycle buses. Returns `false`, and keeps the
/// buses already installed, when called a second time.
pub fn install(builder: LifecycleBuilder) -> bool {
    LIFECYCLE.set(builder.build()).is_ok()
}

/// The installed buses, if the mod has registered.
#[must_use]
pub fn lifecycle() -> Option<&'static Lifecycle> {
    LIFECYCLE.get()
}

// One function per hook. The game calls these from the code a backend's `mod_entry!` writes. Each
// returns at once when nothing is listening, so a hook with no listeners costs one load and one
// length check.

/// Called from the game's `client_tick_pre`.
pub fn client_tick_pre() {
    if let Some(l) = lifecycle().filter(|l| !l.client_tick_start.is_empty()) {
        l.client_tick_start.dispatch(&mut TickView);
    }
}

/// Called from the game's `client_tick_post`.
pub fn client_tick_post() {
    if let Some(l) = lifecycle().filter(|l| !l.client_tick_end.is_empty()) {
        l.client_tick_end.dispatch(&mut TickView);
    }
}

/// Called from the game's `server_starting`.
pub fn server_starting(dedicated: bool) {
    if let Some(l) = lifecycle().filter(|l| !l.server_starting.is_empty()) {
        l.server_starting.dispatch(&mut ServerLifecycleView { dedicated });
    }
}

/// Called from the game's `server_started`.
pub fn server_started(dedicated: bool) {
    if let Some(l) = lifecycle().filter(|l| !l.server_started.is_empty()) {
        l.server_started.dispatch(&mut ServerLifecycleView { dedicated });
    }
}

/// Called from the game's `server_stopping`.
pub fn server_stopping(dedicated: bool) {
    if let Some(l) = lifecycle().filter(|l| !l.server_stopping.is_empty()) {
        l.server_stopping.dispatch(&mut ServerLifecycleView { dedicated });
    }
}

/// Called from the game's `player_logged_in`.
pub fn player_logged_in(player: u128, name: &str) {
    if let Some(l) = lifecycle().filter(|l| !l.player_joined.is_empty()) {
        l.player_joined.dispatch(&mut PlayerConnectionView { player: PlayerId(player), name });
    }
}

/// Called from the game's `player_logged_out`.
pub fn player_logged_out(player: u128, name: &str) {
    if let Some(l) = lifecycle().filter(|l| !l.player_left.is_empty()) {
        l.player_left.dispatch(&mut PlayerConnectionView { player: PlayerId(player), name });
    }
}
