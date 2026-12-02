//! Lifecycle and tick events: moments both games fire with the same contract.
//!
//! Each marker type names an event and its `View` is the data a listener gets. These are the
//! backend-neutral shapes; a backend adapter fills them in from its game's own hook.

use crate::Event;
use sapi_core::PlayerId;

/// The client starts a tick. Fires on the client, even when paused and on the title screen.
pub struct ClientTickStart;
/// The client finished a tick.
pub struct ClientTickEnd;

/// What a client tick listener gets. A tick carries no data.
#[derive(Debug, Default)]
pub struct TickView;

impl Event for ClientTickStart {
    type View<'a> = TickView;
}
impl Event for ClientTickEnd {
    type View<'a> = TickView;
}

/// A server is starting, has started or is stopping.
pub struct ServerStarting;
/// The server finished starting.
pub struct ServerStarted;
/// The server is about to stop.
pub struct ServerStopping;

/// What a server lifecycle listener gets.
#[derive(Debug)]
pub struct ServerLifecycleView {
    /// True for a dedicated server, false for the integrated server of a single-player or LAN world.
    pub dedicated: bool,
}

impl Event for ServerStarting {
    type View<'a> = ServerLifecycleView;
}
impl Event for ServerStarted {
    type View<'a> = ServerLifecycleView;
}
impl Event for ServerStopping {
    type View<'a> = ServerLifecycleView;
}

/// A player joined the server.
pub struct PlayerJoined;
/// A player left the server.
pub struct PlayerLeft;

/// What a player connection listener gets. `name` borrows from the game for the dispatch only.
#[derive(Debug)]
pub struct PlayerConnectionView<'a> {
    /// The player's id.
    pub player: PlayerId,
    /// The player's name.
    pub name: &'a str,
}

impl Event for PlayerJoined {
    type View<'a> = PlayerConnectionView<'a>;
}
impl Event for PlayerLeft {
    type View<'a> = PlayerConnectionView<'a>;
}

use crate::hooks::{HookBuilder, Hooks};
use crate::{EventBus, EventBusBuilder, Options};

/// Collects the lifecycle listeners of a mod while it loads.
///
/// A mod's init function gets one of these and registers listeners on it. The backend adapter then
/// freezes it into a [`Lifecycle`] and calls it from the game's hooks.
#[derive(Default)]
pub struct LifecycleBuilder {
    client_tick_start: EventBusBuilder<ClientTickStart>,
    client_tick_end: EventBusBuilder<ClientTickEnd>,
    server_starting: EventBusBuilder<ServerStarting>,
    server_started: EventBusBuilder<ServerStarted>,
    server_stopping: EventBusBuilder<ServerStopping>,
    player_joined: EventBusBuilder<PlayerJoined>,
    player_left: EventBusBuilder<PlayerLeft>,
    /// Listeners for every other hook both games expose identically. See [`crate::hooks`].
    pub hooks: HookBuilder,
}

impl LifecycleBuilder {
    /// An empty builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Calls `listener` at the start of every client tick.
    pub fn on_client_tick_start(&mut self, options: Options, listener: impl Fn(&mut TickView) + Send + Sync + 'static) {
        self.client_tick_start.register(options, listener);
    }

    /// Calls `listener` at the end of every client tick.
    pub fn on_client_tick_end(&mut self, options: Options, listener: impl Fn(&mut TickView) + Send + Sync + 'static) {
        self.client_tick_end.register(options, listener);
    }

    /// Calls `listener` when a server is starting.
    pub fn on_server_starting(&mut self, options: Options, listener: impl Fn(&mut ServerLifecycleView) + Send + Sync + 'static) {
        self.server_starting.register(options, listener);
    }

    /// Calls `listener` when a server has started.
    pub fn on_server_started(&mut self, options: Options, listener: impl Fn(&mut ServerLifecycleView) + Send + Sync + 'static) {
        self.server_started.register(options, listener);
    }

    /// Calls `listener` when a server is about to stop.
    pub fn on_server_stopping(&mut self, options: Options, listener: impl Fn(&mut ServerLifecycleView) + Send + Sync + 'static) {
        self.server_stopping.register(options, listener);
    }

    /// Calls `listener` when a player joins the server.
    pub fn on_player_joined(&mut self, options: Options, listener: impl for<'a> Fn(&mut PlayerConnectionView<'a>) + Send + Sync + 'static) {
        self.player_joined.register(options, listener);
    }

    /// Calls `listener` when a player leaves the server.
    pub fn on_player_left(&mut self, options: Options, listener: impl for<'a> Fn(&mut PlayerConnectionView<'a>) + Send + Sync + 'static) {
        self.player_left.register(options, listener);
    }

    /// Freezes the listeners.
    #[must_use]
    pub fn build(self) -> Lifecycle {
        Lifecycle {
            client_tick_start: self.client_tick_start.build(),
            client_tick_end: self.client_tick_end.build(),
            server_starting: self.server_starting.build(),
            server_started: self.server_started.build(),
            server_stopping: self.server_stopping.build(),
            player_joined: self.player_joined.build(),
            player_left: self.player_left.build(),
            hooks: self.hooks.build(),
        }
    }
}

/// The frozen lifecycle buses. A backend adapter dispatches through these.
pub struct Lifecycle {
    /// Listeners for the start of a client tick.
    pub client_tick_start: EventBus<ClientTickStart>,
    /// Listeners for the end of a client tick.
    pub client_tick_end: EventBus<ClientTickEnd>,
    /// Listeners for a server starting.
    pub server_starting: EventBus<ServerStarting>,
    /// Listeners for a server having started.
    pub server_started: EventBus<ServerStarted>,
    /// Listeners for a server about to stop.
    pub server_stopping: EventBus<ServerStopping>,
    /// Listeners for a player joining.
    pub player_joined: EventBus<PlayerJoined>,
    /// Listeners for a player leaving.
    pub player_left: EventBus<PlayerLeft>,
    /// Listeners for every other hook both games expose identically.
    pub hooks: Hooks,
}

impl Lifecycle {
    /// The game's hook names that have at least one listener, so an adapter can check that the mod
    /// subscribed to each of them.
    #[must_use]
    pub fn listened(&self) -> Vec<&'static str> {
        let mut names = Vec::new();
        let fixed: [(&'static str, bool); 7] = [
            ("client_tick_pre", !self.client_tick_start.is_empty()),
            ("client_tick_post", !self.client_tick_end.is_empty()),
            ("server_starting", !self.server_starting.is_empty()),
            ("server_started", !self.server_started.is_empty()),
            ("server_stopping", !self.server_stopping.is_empty()),
            ("player_logged_in", !self.player_joined.is_empty()),
            ("player_logged_out", !self.player_left.is_empty()),
        ];
        names.extend(fixed.iter().filter(|(_, listened)| *listened).map(|(name, _)| *name));
        names.extend(self.hooks.listened());
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    #[test]
    fn registered_listeners_end_up_on_the_right_bus() {
        let ticks = Arc::new(AtomicUsize::new(0));
        let joins = Arc::new(AtomicUsize::new(0));
        let (t, j) = (Arc::clone(&ticks), Arc::clone(&joins));
        let mut builder = LifecycleBuilder::new();
        builder.on_client_tick_start(Options::default(), move |_| {
            t.fetch_add(1, Ordering::Relaxed);
        });
        builder.on_player_joined(Options::default(), move |e| {
            assert_eq!(e.name, "Alex");
            j.fetch_add(1, Ordering::Relaxed);
        });
        let lifecycle = builder.build();

        lifecycle.client_tick_start.dispatch(&mut TickView);
        lifecycle.client_tick_start.dispatch(&mut TickView);
        lifecycle.player_joined.dispatch(&mut PlayerConnectionView { player: PlayerId(7), name: "Alex" });

        assert_eq!(ticks.load(Ordering::Relaxed), 2);
        assert_eq!(joins.load(Ordering::Relaxed), 1);
        assert!(lifecycle.client_tick_end.is_empty());
        assert!(lifecycle.server_started.is_empty());
        assert_eq!(lifecycle.listened(), ["client_tick_pre", "player_logged_in"]);
    }
}
