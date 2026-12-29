//! Work repeated every frame while something moves, and eased transitions.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use slotmap::{SlotMap, new_key_type};

use crate::easing::{Easing, lerp};
use crate::reactive::{Signal, batch, effect, on_cleanup, signal, untrack};
use crate::tree::with_tree;
use crate::views::{IntoProp, Prop};

new_key_type! {
    struct TickerId;
}

struct Slot {
    /// Taken out while it runs.
    step: Option<Box<dyn FnMut(f32) -> bool>>,
    running: bool,
}

thread_local! {
    static TICKERS: RefCell<SlotMap<TickerId, Slot>> = RefCell::default();
}

/// A callback that runs once per frame until it reports that it is done.
///
/// Frames are drawn only while something needs them, so a ticker that has
/// stopped costs nothing. Call [`start`](Self::start) to run it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticker {
    id: TickerId,
}

/// Creates a stopped [`Ticker`] owned by the current scope.
///
/// `step` receives the seconds since the previous frame, zero on the first,
/// and returns whether to go on. Signal writes in it are batched.
pub fn ticker(step: impl FnMut(f32) -> bool + 'static) -> Ticker {
    let id = TICKERS.with_borrow_mut(|t| {
        t.insert(Slot {
            step: Some(Box::new(step)),
            running: false,
        })
    });
    on_cleanup(move || {
        TICKERS.with_borrow_mut(|t| t.remove(id));
    });
    Ticker { id }
}

impl Ticker {
    /// Runs the callback from the next frame on. Does nothing if it already runs.
    pub fn start(&self) {
        TICKERS.with_borrow_mut(|t| {
            if let Some(slot) = t.get_mut(self.id) {
                slot.running = true;
            }
        });
        with_tree(|t| t.frame_requested = true);
    }
}

/// A value that eases to `target` over `seconds` whenever the target changes.
/// It starts at the target. [`transition_with`] takes another curve.
///
/// ```no_run
/// # use whiplash::prelude::*;
/// # let night = signal(false);
/// let dim = transition(move || if night.get() { 1.0 } else { 0.0 }, 0.3);
/// ```
pub fn transition(target: impl IntoProp<f32>, seconds: f32) -> Signal<f32> {
    transition_with(target, seconds, Easing::default())
}

/// A [`transition`] along the curve `easing`.
pub fn transition_with(target: impl IntoProp<f32>, seconds: f32, easing: Easing) -> Signal<f32> {
    #[derive(Clone, Copy)]
    struct Run {
        from: f32,
        to: f32,
        progress: f32,
    }
    let read = match target.into_prop() {
        Prop::Static(value) => return signal(value),
        Prop::Dynamic(read) => read,
    };
    let start = untrack(|| read());
    let value = signal(start);
    let run = Rc::new(Cell::new(Run {
        from: start,
        to: start,
        progress: 1.0,
    }));
    let ticker = ticker({
        let run = run.clone();
        move |dt| {
            let mut r = run.get();
            r.progress = (r.progress + dt / seconds).min(1.0);
            run.set(r);
            value.set(lerp(r.from, r.to, easing.at(r.progress)));
            r.progress < 1.0
        }
    });
    effect(move || {
        let to = read();
        if to != run.get().to {
            run.set(Run {
                from: value.get_untracked(),
                to,
                progress: 0.0,
            });
            ticker.start();
        }
    });
    value
}

/// Runs every started ticker; returns whether any goes on.
pub(crate) fn run_tickers(dt: f32) -> bool {
    let running: Vec<TickerId> = TICKERS.with_borrow(|t| {
        t.iter()
            .filter_map(|(id, slot)| slot.running.then_some(id))
            .collect()
    });
    batch(|| {
        for id in running {
            let step = TICKERS.with_borrow_mut(|t| {
                let slot = t.get_mut(id)?;
                slot.running = false;
                slot.step.take()
            });
            let Some(mut step) = step else {
                continue;
            };
            let go_on = step(dt);
            TICKERS.with_borrow_mut(|t| {
                if let Some(slot) = t.get_mut(id) {
                    slot.step = Some(step);
                    // The callback may have started its own ticker again.
                    slot.running |= go_on;
                }
            });
        }
    });
    TICKERS.with_borrow(|t| t.values().any(|slot| slot.running))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reactive::signal;

    #[test]
    fn a_transition_ends_exactly_on_its_target() {
        let on = signal(false);
        let value = transition(move || if on.get() { 1.0 } else { 0.0 }, 1.0);
        assert!(!run_tickers(0.1));
        on.set(true);
        assert!(run_tickers(0.5));
        assert_eq!(value.get_untracked(), 0.5);
        assert!(!run_tickers(0.7));
        assert_eq!(value.get_untracked(), 1.0);
    }

    #[test]
    fn runs_until_done_and_restarts() {
        let left = signal(2);
        let ticker = ticker(move |_| {
            left.update(|n| *n -= 1);
            left.get_untracked() > 0
        });
        assert!(!run_tickers(0.0), "not started");
        ticker.start();
        assert!(run_tickers(0.1));
        assert!(!run_tickers(0.1));
        assert!(!run_tickers(0.1));
        assert_eq!(left.get_untracked(), 0);
        left.set(5);
        ticker.start();
        assert!(run_tickers(0.1));
        assert_eq!(left.get_untracked(), 4);
    }
}
