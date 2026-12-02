//! Dispatch order, cancellation and borrowed views.

use sapi_core::PlayerId;
use sapi_events::lifecycle::{PlayerConnectionView, PlayerJoined};
use sapi_events::{Cancellable, Event, EventBusBuilder, Options};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

struct Numbers;
impl Event for Numbers {
    type View<'a> = Vec<i32>;
}

#[test]
fn higher_priority_runs_first_and_ties_keep_registration_order() {
    let mut builder = EventBusBuilder::<Numbers>::new();
    builder.register(Options::priority(0), |v| v.push(1));
    builder.register(Options::priority(10), |v| v.push(2));
    builder.register(Options::priority(0), |v| v.push(3));
    builder.register(Options::priority(-5), |v| v.push(4));
    builder.register(Options::priority(10), |v| v.push(5));
    let bus = builder.build();
    let mut out = Vec::new();
    bus.dispatch(&mut out);
    assert_eq!(out, [2, 5, 1, 3, 4]);
}

struct Veto;
struct VetoView {
    cancelled: bool,
    seen: Vec<&'static str>,
}
impl Event for Veto {
    type View<'a> = VetoView;
}
impl Cancellable for VetoView {
    fn is_cancelled(&self) -> bool {
        self.cancelled
    }
    fn set_cancelled(&mut self, cancelled: bool) {
        self.cancelled = cancelled;
    }
}

#[test]
fn cancelled_events_skip_listeners_that_did_not_ask_for_them() {
    let mut builder = EventBusBuilder::<Veto>::new();
    builder.register(Options::priority(10), |e| {
        e.seen.push("first");
        e.set_cancelled(true);
    });
    builder.register(Options::priority(0), |e| e.seen.push("skipped"));
    builder.register(Options { priority: -1, receive_cancelled: true }, |e| e.seen.push("monitor"));
    let bus = builder.build();
    let mut event = VetoView { cancelled: false, seen: Vec::new() };
    assert!(bus.dispatch_cancellable(&mut event));
    assert_eq!(event.seen, ["first", "monitor"]);
}

#[test]
fn an_uncancelled_event_reaches_everyone() {
    let mut builder = EventBusBuilder::<Veto>::new();
    builder.register(Options::default(), |e| e.seen.push("a"));
    builder.register(Options::default(), |e| e.seen.push("b"));
    let bus = builder.build();
    let mut event = VetoView { cancelled: false, seen: Vec::new() };
    assert!(!bus.dispatch_cancellable(&mut event));
    assert_eq!(event.seen, ["a", "b"]);
}

#[test]
fn views_can_borrow_from_the_caller() {
    let names = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&names);
    let mut builder = EventBusBuilder::<PlayerJoined>::new();
    builder.register(Options::default(), move |e| sink.lock().unwrap().push(e.name.to_owned()));
    let bus = builder.build();
    let owned = String::from("Alex");
    bus.dispatch(&mut PlayerConnectionView { player: PlayerId(1), name: &owned });
    assert_eq!(*names.lock().unwrap(), ["Alex"]);
}

#[test]
fn an_empty_bus_is_empty() {
    let bus = EventBusBuilder::<Numbers>::new().build();
    assert!(bus.is_empty());
    assert_eq!(bus.len(), 0);
    let mut out = vec![7];
    bus.dispatch(&mut out);
    assert_eq!(out, [7]);
}

#[test]
fn listeners_can_be_shared_across_threads() {
    let count = Arc::new(AtomicUsize::new(0));
    let c = Arc::clone(&count);
    let mut builder = EventBusBuilder::<Numbers>::new();
    builder.register(Options::default(), move |_| {
        c.fetch_add(1, Ordering::Relaxed);
    });
    let bus = Arc::new(builder.build());
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let bus = Arc::clone(&bus);
            std::thread::spawn(move || bus.dispatch(&mut Vec::new()))
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    assert_eq!(count.load(Ordering::Relaxed), 4);
}
