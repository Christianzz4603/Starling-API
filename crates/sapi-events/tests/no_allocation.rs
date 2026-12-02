//! Dispatch must not allocate: it runs inside hot hooks such as the tick.

use sapi_events::lifecycle::{ClientTickStart, TickView};
use sapi_events::{EventBusBuilder, Options};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Counting;
static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

// SAFETY: forwards every call unchanged to the system allocator and only counts allocations.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::SeqCst);
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout);
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

#[test]
fn dispatch_allocates_nothing() {
    static HITS: AtomicUsize = AtomicUsize::new(0);
    let mut builder = EventBusBuilder::<ClientTickStart>::new();
    for priority in 0..8 {
        builder.register(Options::priority(priority), |_| {
            HITS.fetch_add(1, Ordering::Relaxed);
        });
    }
    let bus = builder.build();
    let mut view = TickView;

    let before = ALLOCATIONS.load(Ordering::SeqCst);
    for _ in 0..1000 {
        bus.dispatch(&mut view);
    }
    let after = ALLOCATIONS.load(Ordering::SeqCst);

    assert_eq!(HITS.load(Ordering::Relaxed), 8000);
    assert_eq!(after - before, 0, "dispatch allocated");
}
