//! Work done after a delay, and data that is too old.

use std::cell::RefCell;
use std::time::Duration;

use slotmap::{SlotMap, new_key_type};
use web_time::Instant;

use crate::reactive::{Signal, batch, effect, on_cleanup, signal};

new_key_type! {
    struct TimerId;
}

struct Slot {
    /// Taken out while it runs.
    action: Option<Box<dyn FnMut()>>,
    due: Option<Instant>,
    repeat: Option<Duration>,
}

thread_local! {
    static TIMERS: RefCell<SlotMap<TimerId, Slot>> = RefCell::default();
}

/// Runs a callback after a delay, once or again and again. Between the calls
/// the application sleeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer {
    id: TimerId,
}

/// Creates a stopped [`Timer`] owned by the current scope.
///
/// ```no_run
/// # use std::time::Duration;
/// # use whiplash::prelude::*;
/// let seconds = signal(0);
/// timer(move || seconds.update(|s| *s += 1)).repeat(Duration::from_secs(1));
/// ```
pub fn timer(action: impl FnMut() + 'static) -> Timer {
    let id = TIMERS.with_borrow_mut(|t| {
        t.insert(Slot {
            action: Some(Box::new(action)),
            due: None,
            repeat: None,
        })
    });
    on_cleanup(move || {
        // Dropped after the borrow ends: the callback may own other timers.
        let _slot = TIMERS.with_borrow_mut(|t| t.remove(id));
    });
    Timer { id }
}

impl Timer {
    fn set(&self, delay: Option<Duration>, repeat: Option<Duration>) {
        TIMERS.with_borrow_mut(|t| {
            if let Some(slot) = t.get_mut(self.id) {
                slot.due = delay.and_then(|delay| Instant::now().checked_add(delay));
                slot.repeat = repeat;
            }
        });
    }

    /// Runs the callback once after `delay`. A call that was still due is
    /// forgotten.
    pub fn start(&self, delay: Duration) {
        self.set(Some(delay), None);
    }

    /// Runs the callback every `interval`, first after one interval.
    pub fn repeat(&self, interval: Duration) {
        self.set(Some(interval), Some(interval));
    }

    /// Keeps the timer from running until it is started again.
    pub fn stop(&self) {
        self.set(None, None);
    }
}

/// When the next timer is due.
pub(crate) fn next_due() -> Option<Instant> {
    TIMERS.with_borrow(|t| t.values().filter_map(|slot| slot.due).min())
}

/// Runs every timer due by `now`.
pub(crate) fn run_due(now: Instant) {
    let take = || {
        TIMERS.with_borrow_mut(|t| {
            let due = |slot: &Slot| slot.due.filter(|&due| due <= now);
            let (id, slot) = t
                .iter_mut()
                .filter(|(_, slot)| due(slot).is_some())
                .min_by_key(|(_, slot)| slot.due)?;
            // Counted from when this call was due, so the rate stays exact. Calls
            // missed while the application was busy are left out.
            let after = |start: Instant| start.checked_add(slot.repeat?);
            slot.due = slot
                .due
                .and_then(after)
                .filter(|&due| due > now)
                .or_else(|| after(now));
            Some((id, slot.action.take()?))
        })
    };
    while let Some((id, mut action)) = take() {
        batch(&mut action);
        TIMERS.with_borrow_mut(|t| {
            if let Some(slot) = t.get_mut(id) {
                slot.action = Some(action);
            }
        });
    }
}

impl<T: 'static> Signal<T> {
    /// Whether the signal has not been written for `limit`, to show that a
    /// data source went silent. Writing the same value again counts.
    ///
    /// ```no_run
    /// # use std::time::Duration;
    /// # use whiplash::prelude::*;
    /// # let speed = signal(0);
    /// let lost = speed.stale_after(Duration::from_millis(500));
    /// let shown = move || if lost.get() { "--".to_owned() } else { speed.get().to_string() };
    /// view! { Text(shown) };
    /// ```
    pub fn stale_after(&self, limit: Duration) -> Signal<bool> {
        let source = *self;
        let stale = signal(false);
        let timer = timer(move || stale.set(true));
        effect(move || {
            source.with(|_| ());
            stale.set_if_changed(false);
            timer.start(limit);
        });
        stale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn a_timer_runs_when_due_and_not_before() {
        let runs = signal(0);
        let timer = timer(move || runs.update(|n| *n += 1));
        assert_eq!(next_due(), None);
        let start = Instant::now();
        timer.start(SECOND);
        run_due(start);
        assert_eq!(runs.get_untracked(), 0);
        run_due(start + 2 * SECOND);
        run_due(start + 4 * SECOND);
        assert_eq!((runs.get_untracked(), next_due()), (1, None));
        timer.repeat(SECOND);
        run_due(start + 6 * SECOND);
        run_due(start + 7 * SECOND);
        assert_eq!(runs.get_untracked(), 3);
        timer.stop();
        assert_eq!(next_due(), None);
    }

    #[test]
    fn a_late_call_does_not_delay_the_next_ones() {
        let timer = timer(|| ());
        let due = || next_due().expect("the timer repeats");
        timer.repeat(SECOND);
        let first = due();
        run_due(first + SECOND / 4);
        assert_eq!(due(), first + SECOND);
        // Two calls are missed, so it starts to count again.
        let late = first + 3 * SECOND + SECOND / 4;
        run_due(late);
        assert_eq!(due(), late + SECOND);
    }

    #[test]
    fn a_signal_that_is_not_written_becomes_stale() {
        let speed = signal(1);
        let stale = speed.stale_after(SECOND);
        run_due(Instant::now());
        assert!(!stale.get());
        run_due(Instant::now() + 2 * SECOND);
        assert!(stale.get());
        speed.set(1);
        assert!(!stale.get(), "the same value again is news");
    }
}
