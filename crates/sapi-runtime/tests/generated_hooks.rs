//! The generated glue: cancellation, listeners that ask for cancelled events, and answers written
//! back to the game.

use sapi_events::lifecycle::LifecycleBuilder;
use sapi_events::Options;
use std::sync::atomic::{AtomicUsize, Ordering};

static PLAIN_RAN: AtomicUsize = AtomicUsize::new(0);
static MONITOR_RAN: AtomicUsize = AtomicUsize::new(0);

#[test]
fn generated_hooks_cancel_filter_and_write_answers_back() {
    let mut builder = LifecycleBuilder::new();
    // Cancels wolves. Runs first.
    builder.hooks.on_animal_tame(Options::priority(10), |e| {
        if e.input.kind == "minecraft:wolf" {
            e.cancelled = true;
        }
    });
    // An ordinary listener: skipped once the event is cancelled.
    builder.hooks.on_animal_tame(Options::default(), |_| {
        PLAIN_RAN.fetch_add(1, Ordering::SeqCst);
    });
    // A monitor: still runs on a cancelled event, and can see it is cancelled.
    builder.hooks.on_animal_tame(Options { priority: -1, receive_cancelled: true }, |e| {
        if e.cancelled {
            MONITOR_RAN.fetch_add(1, Ordering::SeqCst);
        }
    });
    // Writes the game's answer slot.
    builder.hooks.on_entity_outline(Options::default(), |e| {
        if e.input.kind == "minecraft:creeper" {
            *e.outline = Some(0x00ff00);
        }
    });
    sapi_runtime::install(builder, &["animal_tame", "entity_outline"]).expect("installs");

    // A wolf is cancelled; the ordinary listener is skipped, the monitor sees it.
    let mut cancelled = false;
    sapi_runtime::hooks::animal_tame(1, 2, 3, "minecraft:wolf", &mut cancelled);
    assert!(cancelled);
    assert_eq!((PLAIN_RAN.load(Ordering::SeqCst), MONITOR_RAN.load(Ordering::SeqCst)), (0, 1));

    // A cat is left alone and everyone runs.
    let mut cancelled = false;
    sapi_runtime::hooks::animal_tame(1, 2, 3, "minecraft:cat", &mut cancelled);
    assert!(!cancelled);
    assert_eq!((PLAIN_RAN.load(Ordering::SeqCst), MONITOR_RAN.load(Ordering::SeqCst)), (1, 1));

    // The game hands over an event another mod already cancelled: only the monitor hears it, and
    // the flag stays set.
    let mut cancelled = true;
    sapi_runtime::hooks::animal_tame(1, 2, 3, "minecraft:cat", &mut cancelled);
    assert!(cancelled);
    assert_eq!((PLAIN_RAN.load(Ordering::SeqCst), MONITOR_RAN.load(Ordering::SeqCst)), (1, 2));

    // An answer slot is written back to the caller, and left alone when nobody answers.
    let mut outline = None;
    sapi_runtime::hooks::entity_outline(5, "minecraft:creeper", &mut outline);
    assert_eq!(outline, Some(0x00ff00));
    let mut outline = Some(7);
    sapi_runtime::hooks::entity_outline(5, "minecraft:cow", &mut outline);
    assert_eq!(outline, Some(7));

    // A hook nobody listens to does nothing.
    sapi_runtime::hooks::creeper_power(1, [0.0, 1.0, 2.0]);
}
