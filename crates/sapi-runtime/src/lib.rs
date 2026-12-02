//! The backend-neutral half of a SAPI mod's entry point.
//!
//! It holds the mod's frozen listeners and one function per hook. A backend adapter's
//! `mod_entry!` macro calls these from the game's own hook methods, so Starling and Sunrise share
//! this code and differ only in the names the macro expands to.

pub mod hooks;

use sapi_core::PlayerId;
use sapi_events::lifecycle::{
    Lifecycle, LifecycleBuilder, PlayerConnectionView, ServerLifecycleView, TickView,
};
use std::fmt;
use std::sync::OnceLock;

static LIFECYCLE: OnceLock<Lifecycle> = OnceLock::new();

/// Why a mod's listeners could not be installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InstallError {
    /// A mod installs its listeners once; this is a second call.
    AlreadyInstalled,
    /// Listeners were registered on hooks the mod did not list in `mod_entry!`. The game decides
    /// what a mod hears when the mod is built, so these listeners would never be called.
    NotSubscribed(Vec<&'static str>),
}

impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyInstalled => write!(f, "listeners were already installed"),
            Self::NotSubscribed(names) => write!(
                f,
                "listeners were registered for {} but the hook is not in the `hooks: [...]` list of `mod_entry!`; add it there",
                names.join(", ")
            ),
        }
    }
}

impl std::error::Error for InstallError {}

/// Freezes `builder` and checks every hook that has a listener is in `subscribed`.
///
/// # Errors
///
/// [`InstallError::NotSubscribed`] names the hooks with listeners that the mod did not subscribe to.
pub fn freeze(builder: LifecycleBuilder, subscribed: &[&str]) -> Result<Lifecycle, InstallError> {
    let lifecycle = builder.build();
    let missing: Vec<&'static str> =
        lifecycle.listened().into_iter().filter(|name| !subscribed.contains(name)).collect();
    if missing.is_empty() {
        Ok(lifecycle)
    } else {
        Err(InstallError::NotSubscribed(missing))
    }
}

/// Freezes `builder` and installs it as this mod's listeners. `subscribed` is the list of hooks the
/// mod's `mod_entry!` implements.
///
/// # Errors
///
/// [`InstallError::NotSubscribed`] when a listener was registered for a hook not in `subscribed`,
/// and [`InstallError::AlreadyInstalled`] on a second call, which keeps the first install.
pub fn install(builder: LifecycleBuilder, subscribed: &[&str]) -> Result<(), InstallError> {
    let lifecycle = freeze(builder, subscribed)?;
    LIFECYCLE.set(lifecycle).map_err(|_| InstallError::AlreadyInstalled)
}

/// The installed listeners, if the mod has registered.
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

#[cfg(test)]
mod tests {
    use super::*;
    use sapi_events::Options;

    #[test]
    fn listening_to_a_hook_the_mod_did_not_subscribe_to_is_refused() {
        let mut builder = LifecycleBuilder::new();
        builder.on_client_tick_start(Options::default(), |_| {});
        builder.on_player_joined(Options::default(), |_| {});
        let error = freeze(builder, &["client_tick_pre"]).err().expect("must be refused");
        assert_eq!(error, InstallError::NotSubscribed(vec!["player_logged_in"]));
        assert!(error.to_string().contains("player_logged_in"));
    }

    #[test]
    fn subscribing_without_listening_is_allowed() {
        assert!(freeze(LifecycleBuilder::new(), &["client_tick_pre"]).is_ok());
    }
}
