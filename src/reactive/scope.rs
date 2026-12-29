//! Owners of signals and effects.

use std::fmt;
use std::marker::PhantomData;

use slotmap::Key;

use super::runtime::{ScopeId, with_runtime};

/// An ownership scope for signals, effects and cleanups.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Scope {
    id: ScopeId,
    _not_send: PhantomData<*const ()>,
}

impl fmt::Debug for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Scope").field(&self.id.data()).finish()
    }
}

impl Scope {
    fn from_id(id: ScopeId) -> Self {
        Self {
            id,
            _not_send: PhantomData,
        }
    }

    /// The scope new signals and effects are currently attached to.
    pub fn current() -> Self {
        with_runtime(|rt| Self::from_id(rt.owner()))
    }

    /// The top-level scope, which lives as long as the thread.
    pub fn root() -> Self {
        with_runtime(|rt| Self::from_id(rt.root()))
    }

    /// Creates a scope owned by this one.
    pub fn child(&self) -> Self {
        with_runtime(|rt| Self::from_id(rt.new_scope(self.id)))
    }

    /// Runs `f` with this scope as the owner and without dependency tracking.
    pub fn run<R>(&self, f: impl FnOnce() -> R) -> R {
        with_runtime(|rt| {
            let prev_owner = rt.owner.replace(Some(self.id));
            let prev_observer = rt.observer.replace(None);
            let out = f();
            rt.owner.set(prev_owner);
            rt.observer.set(prev_observer);
            out
        })
    }

    /// Frees the scope and everything it owns, running its cleanups.
    pub fn dispose(self) {
        with_runtime(|rt| rt.dispose_scope(self.id));
    }
}

/// Runs `f` when the current scope is disposed.
pub fn on_cleanup(f: impl FnOnce() + 'static) {
    with_runtime(|rt| {
        let owner = rt.owner();
        if let Some(s) = rt.scopes.borrow_mut().get_mut(owner) {
            s.cleanups.push(Box::new(f));
        }
    });
}
