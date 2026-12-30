//! Writing to signals from other threads.

use std::cell::RefCell;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use slotmap::KeyData;

use crate::reactive::{Signal, batch};

/// A value on its way to a signal.
struct Slot<T> {
    signal: KeyData,
    /// The latest value sent and not yet applied.
    value: Mutex<Option<T>>,
}

trait Apply: Send + Sync {
    fn apply(&self);
}

impl<T: Send + 'static> Apply for Slot<T> {
    fn apply(&self) {
        let signal = Signal::<T>::from_key(self.signal);
        // Released first: an effect of the write may send again.
        let value = lock(&self.value).take();
        if let Some(value) = value
            && signal.is_alive()
        {
            signal.set(value);
        }
    }
}

/// A panic in another thread leaves the data as it was between two writes.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

type Wake = Box<dyn Fn() + Send>;

#[derive(Default)]
struct Queue {
    slots: Vec<Arc<dyn Apply>>,
    /// Tells the event loop that the queue is no longer empty.
    wake: Option<Wake>,
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue {
    slots: Vec::new(),
    wake: None,
});

pub(crate) fn on_send(wake: impl Fn() + Send + 'static) {
    lock(&QUEUE).wake = Some(Box::new(wake));
}

/// Runs `f` on the UI thread, after everything that was sent before.
#[cfg(any(
    feature = "accessibility",
    all(target_os = "linux", feature = "wayland")
))]
pub(crate) fn run_on_ui(f: impl FnOnce() + Send + 'static) {
    struct Once<F>(Mutex<Option<F>>);

    impl<F: FnOnce() + Send> Apply for Once<F> {
        fn apply(&self) {
            let f = lock(&self.0).take();
            if let Some(f) = f {
                f();
            }
        }
    }

    push(Arc::new(Once(Mutex::new(Some(f)))));
}

fn push(slot: Arc<dyn Apply>) {
    let mut queue = lock(&QUEUE);
    queue.slots.push(slot);
    if queue.slots.len() == 1
        && let Some(wake) = &queue.wake
    {
        wake();
    }
}

/// Applies what other threads have sent, as one update.
pub(crate) fn apply_sent() {
    thread_local! {
        /// Changes places with the queue, so that neither allocates.
        static TAKEN: RefCell<Vec<Arc<dyn Apply>>> = const { RefCell::new(Vec::new()) };
    }
    let mut taken = TAKEN.take();
    std::mem::swap(&mut lock(&QUEUE).slots, &mut taken);
    if !taken.is_empty() {
        batch(|| taken.iter().for_each(|slot| slot.apply()));
        taken.clear();
    }
    TAKEN.set(taken);
}

/// Writes to a [`Signal`] from any thread.
///
/// The value is applied on the UI thread, at the latest before the next frame.
/// A value sent before the last one was applied replaces it, so data may
/// arrive much faster than frames are drawn. Values for a signal whose scope
/// has been disposed are dropped.
pub struct SignalSender<T> {
    slot: Arc<Slot<T>>,
}

impl<T> Clone for SignalSender<T> {
    fn clone(&self) -> Self {
        Self {
            slot: self.slot.clone(),
        }
    }
}

impl<T: Send + 'static> SignalSender<T> {
    /// Sets the signal before the next frame. Does nothing once the signal is gone.
    pub fn send(&self, value: T) {
        // A value that was there is in the queue already.
        if lock(&self.slot.value).replace(value).is_none() {
            push(self.slot.clone());
        }
    }
}

impl<T: Send + 'static> Signal<T> {
    /// A handle that writes to this signal from other threads.
    pub fn sender(&self) -> SignalSender<T> {
        SignalSender {
            slot: Arc::new(Slot {
                signal: self.key(),
                value: Mutex::new(None),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reactive::{Scope, effect, signal};

    /// One test, because the queue is shared by all threads.
    #[test]
    fn only_the_latest_value_is_applied() {
        let speed = signal(0);
        let seen = signal(Vec::new());
        effect(move || {
            let speed = speed.get();
            seen.update(|s| s.push(speed));
        });
        let scope = Scope::current().child();
        let gone = scope.run(|| signal(0)).sender();
        scope.dispose();
        let sender = speed.sender();
        std::thread::spawn(move || {
            gone.send(1);
            (1..=100).for_each(|v| sender.send(v));
        })
        .join()
        .expect("sending does not panic");
        apply_sent();
        apply_sent();
        assert_eq!(seen.get_untracked(), [0, 100]);
    }
}
