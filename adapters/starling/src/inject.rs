//! Listening at Starling's injection points through SAPI events.
//!
//! Starling lets a mod listen at engine functions it does not name as hooks (see
//! `docs/injection.md`). Each listener is a plain function that the game calls with the point's
//! record, so a SAPI mod cannot hand the game a closure. This module bridges the two: for each
//! point the mod asks for, [`inject_point!`](crate::inject_point) writes the listener function the
//! manifest row names, plus a marker type for the point. The listener forwards to a SAPI event bus,
//! and the mod registers ordinary closures on that bus with [`install`].
//!
//! `sapi-surface inject-glue` writes the `inject_point!` calls for a list of points and
//! `inject-rows` writes the matching `[[inject]]` rows, so the two cannot disagree.
//!
//! A mod can only register for a point whose marker exists, so asking for a point the mod did not
//! list is a compile error, not a runtime refusal.
//!
//! This crate names no Starling type: the macro's expansion does, and resolves `mod_api` and
//! `mod_points` in the mod's own crate.

use sapi_events::{Event, EventBus, EventBusBuilder, Options};
use std::any::{Any, TypeId};
use std::fmt;
use std::sync::OnceLock;

/// What a listener at a point is handed: the game's host (of the kind the point takes, or `()`
/// when it takes none) and the point's record, which the listener may change.
///
/// What a record holds depends on the point: its arguments, `cancel` where a head listener may stop
/// the function, and `result` where the return is a value the API carries. The record types are
/// Starling's own (`mod_points::<Name>Args`), so see its `points.json` for each.
pub struct Injected<'a, H, A> {
    /// The game's host for this call.
    pub host: H,
    /// The point's record.
    pub args: &'a mut A,
}

/// A point the mod asked for. Written by [`inject_point!`](crate::inject_point), not by hand.
pub trait Point: Event + Sized + 'static {
    /// The point's name in Starling's catalog.
    const NAME: &'static str;

    /// Where this point's listeners are kept once installed.
    fn slot() -> &'static OnceLock<EventBus<Self>>;
}

/// Why listeners could not be installed.
#[derive(Debug, PartialEq, Eq)]
pub enum InjectError {
    /// Listeners were already installed for this point; a mod installs once.
    AlreadyInstalled(&'static str),
    /// A registration did not match its point's type. This is a bug in SAPI.
    Mismatch(&'static str),
}

impl fmt::Display for InjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyInstalled(name) => write!(
                f,
                "listeners for injection point `{name}` were already installed"
            ),
            Self::Mismatch(name) => {
                write!(f, "internal error registering injection point `{name}`")
            }
        }
    }
}

impl std::error::Error for InjectError {}

struct Pending {
    id: TypeId,
    builder: Box<dyn Any>,
    install: fn(Box<dyn Any>) -> Result<(), InjectError>,
}

fn install_one<P: Point>(builder: Box<dyn Any>) -> Result<(), InjectError> {
    let builder = builder
        .downcast::<EventBusBuilder<P>>()
        .map_err(|_| InjectError::Mismatch(P::NAME))?;
    P::slot()
        .set(builder.build())
        .map_err(|_| InjectError::AlreadyInstalled(P::NAME))
}

/// Collects a mod's listeners for injection points.
#[derive(Default)]
pub struct InjectBuilder {
    pending: Vec<Pending>,
}

impl InjectBuilder {
    /// Adds a listener at point `P`. Listeners run highest priority first, then in the order added.
    pub fn on<P: Point>(
        &mut self,
        options: Options,
        listener: impl for<'a> Fn(&mut P::View<'a>) + Send + Sync + 'static,
    ) {
        let id = TypeId::of::<P>();
        let at = match self.pending.iter().position(|p| p.id == id) {
            Some(at) => at,
            None => {
                self.pending.push(Pending {
                    id,
                    builder: Box::new(EventBusBuilder::<P>::new()),
                    install: install_one::<P>,
                });
                self.pending.len() - 1
            }
        };
        if let Some(builder) = self.pending[at]
            .builder
            .downcast_mut::<EventBusBuilder<P>>()
        {
            builder.register(options, listener);
        }
    }
}

/// Collects the mod's listeners with `register`, then installs them. Call it once, from the mod's
/// init. Until a point has listeners installed, its listener function does nothing.
///
/// # Errors
/// [`InjectError::AlreadyInstalled`] when a point already has listeners.
pub fn install(register: impl FnOnce(&mut InjectBuilder)) -> Result<(), InjectError> {
    let mut builder = InjectBuilder::default();
    register(&mut builder);
    for pending in builder.pending {
        (pending.install)(pending.builder)?;
    }
    Ok(())
}

/// Writes, for one point, the marker type, its event, and the listener function that Starling
/// calls. Normally produced by `sapi-surface inject-glue` rather than written by hand.
///
/// ```ignore
/// sapi_starling::inject_point! {
///     marker: TickBlockEntitiesHead,
///     args: ::mod_points::TickBlockEntitiesArgs,
///     listener: sapi_tick_block_entities_head,
///     name: "tick_block_entities",
///     host: both,
/// }
/// ```
///
/// `host` is the point's `host` in `points.json`: `both` (a `HostSide`), `host` (a `&dyn Host`) or
/// `none` (no host). Use it at the crate root of the mod, which depends on `horizon-mod-api` and
/// `horizon-mod-points`.
#[macro_export]
macro_rules! inject_point {
    (marker: $m:ident, args: $a:ty, listener: $f:ident, name: $n:literal, host: both $(,)?) => {
        $crate::inject_point!(@point $m, $a, $n, ::mod_api::HostSide<'a>);
        #[allow(missing_docs)]
        pub fn $f(host: ::mod_api::HostSide<'_>, args: &mut $a) {
            if let Some(bus) = <$m as $crate::inject::Point>::slot().get() {
                // `HostSide` cannot be shortened as it is, so reborrow the host it holds for the
                // same short lifetime as the record, which is what one event view needs.
                let mut host = host;
                let host = match &mut host {
                    ::mod_api::HostSide::Server(host) => ::mod_api::HostSide::Server(&mut **host),
                    ::mod_api::HostSide::Client(host) => ::mod_api::HostSide::Client(&mut **host),
                };
                bus.dispatch(&mut $crate::inject::Injected { host, args: &mut *args });
            }
        }
    };
    (marker: $m:ident, args: $a:ty, listener: $f:ident, name: $n:literal, host: host $(,)?) => {
        $crate::inject_point!(@point $m, $a, $n, &'a dyn ::mod_api::Host);
        #[allow(missing_docs)]
        pub fn $f(host: &dyn ::mod_api::Host, args: &mut $a) {
            if let Some(bus) = <$m as $crate::inject::Point>::slot().get() {
                bus.dispatch(&mut $crate::inject::Injected { host, args });
            }
        }
    };
    (marker: $m:ident, args: $a:ty, listener: $f:ident, name: $n:literal, host: none $(,)?) => {
        $crate::inject_point!(@point $m, $a, $n, ());
        #[allow(missing_docs)]
        pub fn $f(args: &mut $a) {
            if let Some(bus) = <$m as $crate::inject::Point>::slot().get() {
                bus.dispatch(&mut $crate::inject::Injected { host: (), args });
            }
        }
    };
    (@point $m:ident, $a:ty, $n:literal, $h:ty) => {
        #[allow(missing_docs)]
        pub struct $m;
        impl $crate::events::Event for $m {
            type View<'a> = $crate::inject::Injected<'a, $h, $a>;
        }
        impl $crate::inject::Point for $m {
            const NAME: &'static str = $n;
            fn slot() -> &'static ::std::sync::OnceLock<$crate::events::EventBus<Self>> {
                static SLOT: ::std::sync::OnceLock<$crate::events::EventBus<$m>> = ::std::sync::OnceLock::new();
                &SLOT
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    pub struct Record {
        pub cancel: bool,
        pub trail: Vec<&'static str>,
    }

    // The same expansion `inject_point!` writes, with no game: a point that takes no host.
    macro_rules! test_point {
        ($m:ident, $name:literal) => {
            struct $m;
            impl Event for $m {
                type View<'a> = Injected<'a, (), Record>;
            }
            impl Point for $m {
                const NAME: &'static str = $name;
                fn slot() -> &'static OnceLock<EventBus<Self>> {
                    static SLOT: OnceLock<EventBus<$m>> = OnceLock::new();
                    &SLOT
                }
            }
        };
    }

    fn fire<P>(args: &mut Record)
    where
        P: Point + for<'a> Event<View<'a> = Injected<'a, (), Record>>,
    {
        if let Some(bus) = P::slot().get() {
            bus.dispatch(&mut Injected { host: (), args });
        }
    }

    test_point!(Ordered, "ordered");
    test_point!(Silent, "silent");
    test_point!(Twice, "twice");
    test_point!(Other, "other");

    #[test]
    fn listeners_run_by_priority_then_registration_and_may_change_the_record() {
        install(|b| {
            b.on::<Ordered>(Options::priority(0), |e| e.args.trail.push("first at 0"));
            b.on::<Ordered>(Options::priority(10), |e| e.args.trail.push("high"));
            b.on::<Ordered>(Options::priority(0), |e| {
                e.args.trail.push("second at 0");
                e.args.cancel = true;
            });
        })
        .unwrap();
        let mut record = Record {
            cancel: false,
            trail: Vec::new(),
        };
        fire::<Ordered>(&mut record);
        assert_eq!(record.trail, ["high", "first at 0", "second at 0"]);
        assert!(record.cancel);
    }

    #[test]
    fn a_point_with_no_listeners_does_nothing() {
        let mut record = Record {
            cancel: false,
            trail: Vec::new(),
        };
        fire::<Silent>(&mut record);
        assert!(record.trail.is_empty() && !record.cancel);
        assert!(
            Silent::slot().get().is_none(),
            "nothing is stored until a listener is installed"
        );
    }

    #[test]
    fn a_second_install_for_a_point_is_refused_and_the_first_stays() {
        install(|b| b.on::<Twice>(Options::default(), |e| e.args.trail.push("kept"))).unwrap();
        let again = install(|b| b.on::<Twice>(Options::default(), |e| e.args.trail.push("new")));
        assert_eq!(again, Err(InjectError::AlreadyInstalled("twice")));
        let mut record = Record {
            cancel: false,
            trail: Vec::new(),
        };
        fire::<Twice>(&mut record);
        assert_eq!(record.trail, ["kept"]);
    }

    #[test]
    fn listeners_for_different_points_stay_apart() {
        let seen = std::sync::Arc::new(Mutex::new(0));
        let counter = std::sync::Arc::clone(&seen);
        install(|b| b.on::<Other>(Options::default(), move |_| *counter.lock().unwrap() += 1))
            .unwrap();
        let mut record = Record {
            cancel: false,
            trail: Vec::new(),
        };
        fire::<Silent>(&mut record);
        assert_eq!(*seen.lock().unwrap(), 0);
        fire::<Other>(&mut record);
        assert_eq!(*seen.lock().unwrap(), 1);
    }
}
