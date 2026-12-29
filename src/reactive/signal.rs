//! Values that are followed.

use std::any::Any;
use std::cell::RefCell;
use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;

use slotmap::{Key, KeyData};

use super::runtime::{SignalId, SignalSlot, with_runtime};

/// A reactive value.
///
/// Reading it inside an [`effect`](crate::effect) (or a widget property closure) subscribes
/// that effect; writing it re-runs every subscriber. The handle is `Copy`, so
/// it can be moved into any number of closures.
pub struct Signal<T: 'static> {
    id: SignalId,
    _marker: Marker<T>,
}

/// Covariant in `T`, and `!Send` because the value lives in a thread-local runtime.
type Marker<T> = PhantomData<(fn() -> T, *const ())>;

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Signal<T> {}

impl<T> PartialEq for Signal<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<T> Eq for Signal<T> {}

/// Shows the value and follows it, so that text can contain it: `"{count}"`.
impl<T: fmt::Display + 'static> fmt::Display for Signal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.with(|value| value.fmt(f))
    }
}

impl<T> fmt::Debug for Signal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Signal").field(&self.id.data()).finish()
    }
}

/// Creates a signal owned by the current scope.
pub fn signal<T: 'static>(value: T) -> Signal<T> {
    with_runtime(|rt| {
        let owner = rt.owner();
        let id = rt.signals.borrow_mut().insert(SignalSlot {
            value: Rc::new(RefCell::new(value)),
            subscribers: Vec::new(),
        });
        if let Some(s) = rt.scopes.borrow_mut().get_mut(owner) {
            s.signals.push(id);
        }
        Signal {
            id,
            _marker: PhantomData,
        }
    })
}

impl<T: 'static> Signal<T> {
    fn cell(&self) -> Rc<RefCell<dyn Any>> {
        with_runtime(|rt| {
            rt.signals
                .borrow()
                .get(self.id)
                .map(|s| s.value.clone())
                .expect("signal used after its scope was disposed")
        })
    }

    /// Reads the value through `f` and subscribes the running effect.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        with_runtime(|rt| rt.track(self.id));
        self.with_untracked(f)
    }

    /// Reads the value through `f` without subscribing.
    pub fn with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let cell = self.cell();
        let value = cell.borrow();
        f(value.downcast_ref().expect("signal type mismatch"))
    }

    /// A copy of the value; subscribes the running effect.
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(T::clone)
    }

    /// A copy of the value without subscribing.
    pub fn get_untracked(&self) -> T
    where
        T: Clone,
    {
        self.with_untracked(T::clone)
    }

    /// Replaces the value and notifies subscribers.
    pub fn set(&self, value: T) {
        self.update(|v| *v = value);
    }

    /// Replaces the value and notifies subscribers only if it is another one.
    pub fn set_if_changed(&self, value: T)
    where
        T: PartialEq,
    {
        if self.with_untracked(|old| *old != value) {
            self.set(value);
        }
    }

    /// Modifies the value in place and notifies subscribers.
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        {
            let cell = self.cell();
            let mut value = cell.borrow_mut();
            f(value.downcast_mut().expect("signal type mismatch"));
        }
        with_runtime(|rt| rt.notify(self.id));
    }

    pub(crate) fn key(&self) -> KeyData {
        self.id.data()
    }

    pub(crate) fn from_key(key: KeyData) -> Self {
        Self {
            id: key.into(),
            _marker: PhantomData,
        }
    }

    /// Whether the signal still exists.
    pub(crate) fn is_alive(&self) -> bool {
        with_runtime(|rt| rt.signals.borrow().contains_key(self.id))
    }
}
