//! Which effects read which signals, and who owns them.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use slotmap::{SlotMap, new_key_type};

new_key_type! {
    pub struct SignalId;
    pub struct EffectId;
    pub struct ScopeId;
}

pub struct SignalSlot {
    pub value: Rc<RefCell<dyn Any>>,
    pub subscribers: Vec<EffectId>,
}

pub struct EffectSlot {
    /// Taken out while it runs.
    pub run: Option<Box<dyn FnMut()>>,
    /// The signals it read, each once, in the order of the first read.
    pub sources: Vec<SignalId>,
    /// How many of the sources the current run has read so far. The rest are
    /// from the run before.
    pub reads: usize,
    /// Owns whatever the effect creates while running; cleared before each run.
    pub scope: ScopeId,
    pub queued: bool,
}

#[derive(Default)]
pub struct ScopeSlot {
    pub parent: Option<ScopeId>,
    pub children: Vec<ScopeId>,
    pub signals: Vec<SignalId>,
    pub effects: Vec<EffectId>,
    pub cleanups: Vec<Box<dyn FnOnce()>>,
}

#[derive(Default)]
pub struct Runtime {
    pub signals: RefCell<SlotMap<SignalId, SignalSlot>>,
    pub effects: RefCell<SlotMap<EffectId, EffectSlot>>,
    pub scopes: RefCell<SlotMap<ScopeId, ScopeSlot>>,
    pub root: Cell<Option<ScopeId>>,
    pub owner: Cell<Option<ScopeId>>,
    pub observer: Cell<Option<EffectId>>,
    pub queue: RefCell<VecDeque<EffectId>>,
    pub batch_depth: Cell<u32>,
    pub flushing: Cell<bool>,
}

thread_local! {
    static RUNTIME: Runtime = Runtime::default();
}

pub fn with_runtime<R>(f: impl FnOnce(&Runtime) -> R) -> R {
    RUNTIME.with(f)
}

impl Runtime {
    pub fn root(&self) -> ScopeId {
        self.root.get().unwrap_or_else(|| {
            let id = self.scopes.borrow_mut().insert(ScopeSlot::default());
            self.root.set(Some(id));
            id
        })
    }

    pub fn owner(&self) -> ScopeId {
        if let Some(owner) = self.owner.get() {
            return owner;
        }
        let root = self.root();
        self.owner.set(Some(root));
        root
    }

    pub fn new_scope(&self, parent: ScopeId) -> ScopeId {
        let mut scopes = self.scopes.borrow_mut();
        let id = scopes.insert(ScopeSlot {
            parent: Some(parent),
            ..Default::default()
        });
        if let Some(p) = scopes.get_mut(parent) {
            p.children.push(id);
        }
        id
    }

    /// Runs `f` with these in charge of what it creates and what it reads.
    pub fn within<R>(
        &self,
        owner: Option<ScopeId>,
        observer: Option<EffectId>,
        f: impl FnOnce() -> R,
    ) -> R {
        let before = (self.owner.replace(owner), self.observer.replace(observer));
        let out = f();
        self.owner.set(before.0);
        self.observer.set(before.1);
        out
    }

    pub fn track(&self, signal: SignalId) {
        let Some(id) = self.observer.get() else {
            return;
        };
        let mut effects = self.effects.borrow_mut();
        let Some(effect) = effects.get_mut(id) else {
            return;
        };
        let (read, rest) = effect.sources.split_at(effect.reads);
        if read.contains(&signal) || !self.signals.borrow().contains_key(signal) {
            return;
        }
        // An effect mostly reads the same signals again, in the same order.
        if rest.first() != Some(&signal) {
            let outdated = effect.sources.split_off(effect.reads);
            effect.sources.push(signal);
            self.unsubscribe(id, &outdated);
            self.signals.borrow_mut()[signal].subscribers.push(id);
        }
        effect.reads += 1;
    }

    pub fn notify(&self, signal: SignalId) {
        if let Some(slot) = self.signals.borrow().get(signal) {
            let mut effects = self.effects.borrow_mut();
            let mut queue = self.queue.borrow_mut();
            for &id in &slot.subscribers {
                let Some(e) = effects.get_mut(id) else {
                    continue;
                };
                // A running effect that has not read the signal yet will see
                // the new value.
                let up_to_date = e.run.is_none() && !e.sources[..e.reads].contains(&signal);
                if !e.queued && !up_to_date {
                    e.queued = true;
                    queue.push_back(id);
                }
            }
        }
        if self.batch_depth.get() == 0 {
            self.flush();
        }
    }

    pub fn flush(&self) {
        if self.flushing.replace(true) {
            return;
        }
        let next = || self.queue.borrow_mut().pop_front();
        while let Some(id) = next() {
            self.run_effect(id);
        }
        self.flushing.set(false);
    }

    pub fn unsubscribe(&self, effect: EffectId, sources: &[SignalId]) {
        let mut signals = self.signals.borrow_mut();
        for &s in sources {
            if let Some(slot) = signals.get_mut(s) {
                slot.subscribers.retain(|&e| e != effect);
            }
        }
    }

    pub fn run_effect(&self, id: EffectId) {
        let (mut run, scope) = {
            let mut effects = self.effects.borrow_mut();
            let Some(e) = effects.get_mut(id) else {
                return;
            };
            e.queued = false;
            let Some(run) = e.run.take() else {
                return;
            };
            e.reads = 0;
            (run, e.scope)
        };
        self.dispose_contents(scope);

        self.within(Some(scope), Some(id), &mut run);

        if let Some(e) = self.effects.borrow_mut().get_mut(id) {
            e.run = Some(run);
            if e.reads < e.sources.len() {
                let outdated = e.sources.split_off(e.reads);
                self.unsubscribe(id, &outdated);
            }
        }
    }

    /// Frees everything a scope owns but keeps the scope itself.
    pub fn dispose_contents(&self, id: ScopeId) {
        let slot = match self.scopes.borrow_mut().get_mut(id) {
            Some(s) => {
                let parent = s.parent;
                let empty = ScopeSlot {
                    parent,
                    ..Default::default()
                };
                std::mem::replace(s, empty)
            }
            None => return,
        };
        for cleanup in slot.cleanups {
            cleanup();
        }
        for child in slot.children {
            self.dispose_contents(child);
            self.scopes.borrow_mut().remove(child);
        }
        for effect in slot.effects {
            let removed = self.effects.borrow_mut().remove(effect);
            if let Some(e) = removed {
                self.unsubscribe(effect, &e.sources);
                self.dispose_contents(e.scope);
                self.scopes.borrow_mut().remove(e.scope);
            }
        }
        let mut signals = self.signals.borrow_mut();
        for signal in slot.signals {
            signals.remove(signal);
        }
    }

    pub fn dispose_scope(&self, id: ScopeId) {
        self.dispose_contents(id);
        let removed = self.scopes.borrow_mut().remove(id);
        if let Some(parent) = removed.and_then(|s| s.parent)
            && let Some(p) = self.scopes.borrow_mut().get_mut(parent)
        {
            p.children.retain(|&c| c != id);
        }
    }
}
