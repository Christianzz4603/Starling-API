//! Backend-neutral event buses.
//!
//! An [`EventBus`] holds the listeners for one kind of event. A mod builds its buses while it
//! loads, with [`EventBusBuilder`], and then only dispatches through them. Dispatch walks a
//! fixed slice, takes no lock and allocates nothing, so it is safe to call from a hot hook such as a
//! tick.
//!
//! The order matches the games' own hook order: higher [`Options::priority`] first, then the
//! order of registration.
//!
//! ```
//! use sapi_events::{Event, EventBusBuilder, Options};
//!
//! struct Greeting;
//! impl Event for Greeting {
//!     type View<'a> = &'a mut Vec<String>;
//! }
//!
//! let mut builder = EventBusBuilder::<Greeting>::new();
//! builder.register(Options::default(), |log| log.push("hello".to_owned()));
//! let bus = builder.build();
//!
//! let mut log = Vec::new();
//! bus.dispatch(&mut &mut log);
//! assert_eq!(log, ["hello"]);
//! ```

pub mod hooks;
pub mod lifecycle;

/// A kind of event. The type is a marker; [`Event::View`] is what listeners receive.
///
/// `View` borrows from the game's own data for the length of one dispatch, which is why it is
/// generic over a lifetime.
pub trait Event {
    /// What a listener is handed. Listeners get `&mut View`, so an event can carry values a
    /// listener may change.
    type View<'a>;
}

/// An event a listener can cancel.
pub trait Cancellable {
    /// Whether a listener has cancelled the event.
    fn is_cancelled(&self) -> bool;
    /// Sets or clears the cancellation.
    fn set_cancelled(&mut self, cancelled: bool);
}

/// How a listener is registered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Higher runs first. Ties run in registration order.
    pub priority: i32,
    /// Whether the listener still runs after another one cancelled the event. Only
    /// [`EventBus::dispatch_cancellable`] looks at it.
    pub receive_cancelled: bool,
}

impl Options {
    /// Options with this priority and the defaults otherwise.
    #[must_use]
    pub fn priority(priority: i32) -> Self {
        Self { priority, ..Self::default() }
    }
}

type Callback<E> = Box<dyn for<'a> Fn(&mut <E as Event>::View<'a>) + Send + Sync>;

struct Entry<E: Event> {
    options: Options,
    callback: Callback<E>,
}

/// Collects listeners while a mod loads, then freezes them into an [`EventBus`].
pub struct EventBusBuilder<E: Event> {
    entries: Vec<Entry<E>>,
}

impl<E: Event> Default for EventBusBuilder<E> {
    fn default() -> Self {
        Self::new()
    }
}

impl<E: Event> EventBusBuilder<E> {
    /// An empty builder.
    #[must_use]
    pub fn new() -> Self {
        Self { entries: Vec::new() }
    }

    /// Adds a listener.
    pub fn register<F>(&mut self, options: Options, listener: F)
    where
        F: for<'a> Fn(&mut E::View<'a>) + Send + Sync + 'static,
    {
        self.entries.push(Entry { options, callback: Box::new(listener) });
    }

    /// Freezes the listeners into a bus. The sort is stable, so listeners of equal priority keep
    /// the order they were registered in.
    #[must_use]
    pub fn build(mut self) -> EventBus<E> {
        self.entries.sort_by_key(|entry| std::cmp::Reverse(entry.options.priority));
        EventBus { entries: self.entries.into_boxed_slice() }
    }
}

/// The frozen listeners of one kind of event.
pub struct EventBus<E: Event> {
    entries: Box<[Entry<E>]>,
}

impl<E: Event> EventBus<E> {
    /// How many listeners the bus has.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the bus has no listeners. A hook with no listeners can skip building its event.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Calls every listener, in order, with the event.
    pub fn dispatch(&self, event: &mut E::View<'_>) {
        for entry in self.entries.iter() {
            (entry.callback)(event);
        }
    }

    /// Calls the listeners in order, skipping those that did not ask for cancelled events once a
    /// listener has cancelled the event. Returns whether the event ended up cancelled.
    pub fn dispatch_cancellable(&self, event: &mut E::View<'_>) -> bool
    where
        for<'a> E::View<'a>: Cancellable,
    {
        for entry in self.entries.iter() {
            if event.is_cancelled() && !entry.options.receive_cancelled {
                continue;
            }
            (entry.callback)(event);
        }
        event.is_cancelled()
    }
}
