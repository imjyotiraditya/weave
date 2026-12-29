//! Fine-grained reactivity.
//!
//! State lives in [`Signal`]s. An [`effect`] records the signals it reads
//! while it runs and runs again only when one of them is written. Widgets
//! bind their properties through effects, so a write updates exactly the
//! properties that read the signal and nothing else.
//!
//! Every signal and effect belongs to the [`Scope`] that was current when it
//! was created. Disposing a scope frees everything created in it, which is
//! how conditional and repeated parts of the tree release their state.
//!
//! The runtime is per thread: signals are `!Send` and must be used on the
//! thread that created them. Use [`SignalSender`](crate::SignalSender) to
//! write to a signal from another thread.

mod runtime;
mod scope;
pub(crate) mod sender;
mod signal;
pub(crate) mod ticker;
pub(crate) mod timer;

use self::runtime::{EffectSlot, with_runtime};

pub use self::scope::{Scope, on_cleanup};
pub use self::signal::{Signal, signal};

/// Runs `f` without recording the signals it reads.
pub fn untrack<R>(f: impl FnOnce() -> R) -> R {
    with_runtime(|rt| {
        let prev = rt.observer.replace(None);
        let out = f();
        rt.observer.set(prev);
        out
    })
}

/// Defers effects until `f` returns, so several writes cause one update.
pub fn batch<R>(f: impl FnOnce() -> R) -> R {
    with_runtime(|rt| rt.batch_depth.set(rt.batch_depth.get() + 1));
    let out = f();
    with_runtime(|rt| {
        rt.batch_depth.set(rt.batch_depth.get() - 1);
        if rt.batch_depth.get() == 0 {
            rt.flush();
        }
    });
    out
}

/// Runs `f` now, and again whenever a signal it read is written.
///
/// Anything `f` creates is owned by the effect and freed before the next run.
pub fn effect(f: impl FnMut() + 'static) {
    with_runtime(|rt| {
        let owner = rt.owner();
        let scope = rt.new_scope(owner);
        let id = rt.effects.borrow_mut().insert(EffectSlot {
            run: Some(Box::new(f)),
            sources: Vec::new(),
            reads: 0,
            scope,
            queued: false,
        });
        if let Some(s) = rt.scopes.borrow_mut().get_mut(owner) {
            s.effects.push(id);
        }
        rt.run_effect(id);
    });
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    #[test]
    fn effect_reruns_only_for_its_sources() {
        let a = signal(1);
        let b = signal(10);
        let runs = Rc::new(Cell::new(0));
        let seen = Rc::new(Cell::new(0));
        effect({
            let (runs, seen) = (runs.clone(), seen.clone());
            move || {
                runs.set(runs.get() + 1);
                seen.set(a.get());
            }
        });
        assert_eq!((runs.get(), seen.get()), (1, 1));
        b.set(11);
        assert_eq!(runs.get(), 1);
        a.set(2);
        assert_eq!((runs.get(), seen.get()), (2, 2));
    }

    #[test]
    fn dynamic_dependencies_are_retracked() {
        let flag = signal(true);
        let a = signal(1);
        let b = signal(2);
        let runs = Rc::new(Cell::new(0));
        effect({
            let runs = runs.clone();
            move || {
                runs.set(runs.get() + 1);
                if flag.get() {
                    a.get()
                } else {
                    b.get()
                };
            }
        });
        flag.set(false);
        assert_eq!(runs.get(), 2);
        a.set(5);
        assert_eq!(runs.get(), 2, "a is no longer read");
        b.set(5);
        assert_eq!(runs.get(), 3);
    }

    #[test]
    fn an_effect_may_write_a_signal_before_reading_it() {
        let input = signal(1);
        let double = signal(0);
        let runs = Rc::new(Cell::new(0));
        effect({
            let runs = runs.clone();
            move || {
                runs.set(runs.get() + 1);
                double.set(input.get() * 2);
                double.get();
            }
        });
        input.set(2);
        assert_eq!((runs.get(), double.get_untracked()), (2, 4));
        double.set(0);
        assert_eq!((runs.get(), double.get_untracked()), (3, 4));
    }

    #[test]
    #[should_panic(expected = "after its scope was disposed")]
    fn reading_a_disposed_signal_is_an_error() {
        let scope = Scope::current().child();
        let value = scope.run(|| signal(1));
        scope.dispose();
        value.get();
    }

    #[test]
    fn batch_coalesces_writes() {
        let a = signal(0);
        let runs = Rc::new(Cell::new(0));
        effect({
            let runs = runs.clone();
            move || {
                a.get();
                runs.set(runs.get() + 1);
            }
        });
        batch(|| {
            a.set(1);
            a.set(2);
        });
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn disposing_a_scope_stops_its_effects_and_runs_cleanups() {
        let a = signal(0);
        let runs = Rc::new(Cell::new(0));
        let cleaned = Rc::new(Cell::new(false));
        let scope = Scope::current().child();
        scope.run(|| {
            let runs = runs.clone();
            effect(move || {
                a.get();
                runs.set(runs.get() + 1);
            });
            let cleaned = cleaned.clone();
            on_cleanup(move || cleaned.set(true));
        });
        a.set(1);
        assert_eq!(runs.get(), 2);
        scope.dispose();
        assert!(cleaned.get());
        a.set(2);
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn scope_run_does_not_track() {
        let a = signal(0);
        let runs = Rc::new(Cell::new(0));
        effect({
            let runs = runs.clone();
            move || {
                runs.set(runs.get() + 1);
                Scope::current().run(|| a.get());
            }
        });
        a.set(1);
        assert_eq!(runs.get(), 1);
    }

    #[test]
    fn setting_the_same_value_can_be_silent() {
        let value = signal(1);
        let runs = signal(0);
        effect(move || {
            value.get();
            runs.update(|n| *n += 1);
        });
        value.set_if_changed(1);
        assert_eq!(runs.get_untracked(), 1);
        value.set_if_changed(2);
        assert_eq!(runs.get_untracked(), 2);
    }
}
