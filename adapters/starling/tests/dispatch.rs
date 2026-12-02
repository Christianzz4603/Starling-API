//! The glue functions reach the listeners a mod registered.

use sapi_starling::events::lifecycle::LifecycleBuilder;
use sapi_starling::events::Options;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

const SUBSCRIBED: [&str; 4] = ["client_tick_pre", "server_starting", "player_logged_in", "player_logged_out"];
static TICKS: AtomicUsize = AtomicUsize::new(0);
static DEDICATED_STARTS: AtomicUsize = AtomicUsize::new(0);
static LAST_JOIN_ID: AtomicU64 = AtomicU64::new(0);
static LEAVES: AtomicUsize = AtomicUsize::new(0);

#[test]
fn hooks_reach_listeners_and_nothing_runs_before_install() {
    // Before install, every glue function is a no-op rather than a panic.
    sapi_starling::client_tick_pre();
    sapi_starling::player_logged_in(1, "Alex");
    assert_eq!(TICKS.load(Ordering::SeqCst), 0);

    let mut builder = LifecycleBuilder::new();
    builder.on_client_tick_start(Options::default(), |_| {
        TICKS.fetch_add(1, Ordering::SeqCst);
    });
    builder.on_server_starting(Options::default(), |e| {
        if e.dedicated {
            DEDICATED_STARTS.fetch_add(1, Ordering::SeqCst);
        }
    });
    builder.on_player_joined(Options::default(), |e| {
        assert_eq!(e.name, "Alex");
        LAST_JOIN_ID.store(e.player.0 as u64, Ordering::SeqCst);
    });
    builder.on_player_left(Options::default(), |_| {
        LEAVES.fetch_add(1, Ordering::SeqCst);
    });
    assert!(sapi_starling::install(builder, &SUBSCRIBED).is_ok());
    // The buses are frozen after the first install; a second one is refused and changes nothing.
    assert_eq!(
        sapi_starling::install(LifecycleBuilder::new(), &[]),
        Err(sapi_starling::InstallError::AlreadyInstalled)
    );

    sapi_starling::client_tick_pre();
    sapi_starling::client_tick_pre();
    sapi_starling::client_tick_post(); // nobody listens to the end of a tick
    sapi_starling::server_starting(true);
    sapi_starling::server_starting(false);
    sapi_starling::player_logged_in(42, "Alex");
    sapi_starling::player_logged_out(42, "Alex");

    assert_eq!(TICKS.load(Ordering::SeqCst), 2);
    assert_eq!(DEDICATED_STARTS.load(Ordering::SeqCst), 1);
    assert_eq!(LAST_JOIN_ID.load(Ordering::SeqCst), 42);
    assert_eq!(LEAVES.load(Ordering::SeqCst), 1);
}
