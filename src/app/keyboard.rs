//! Keyboard input: who receives a key, and moving the focus.
//!
//! A key goes to the focused view and then to each view around it, until one
//! uses it. What is left moves the focus (Tab), clicks the focused view (Enter
//! and Space), or goes to the application.

use winit::keyboard::{Key, ModifiersState, NamedKey};

use crate::tree::{focus, with_tree};

/// A key that went down or up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    pub key: Key,
    /// What pressing it writes; empty for keys that write nothing.
    pub text: String,
    /// Whether it went down.
    pub pressed: bool,
    /// Sent again because the key is held down.
    pub repeat: bool,
    pub modifiers: ModifiersState,
}

impl KeyEvent {
    /// Whether it went down as part of a shortcut: with Control, or with
    /// Command on a Mac.
    pub(crate) fn is_shortcut(&self) -> bool {
        let m = self.modifiers;
        let held = if cfg!(target_os = "macos") {
            m.super_key()
        } else {
            m.control_key()
        };
        // Control and Alt together write characters on many keyboards.
        self.pressed && held && !m.alt_key()
    }
}

/// Returns whether a view used the key.
pub(crate) fn send_key(event: &KeyEvent) -> bool {
    let focused = with_tree(|t| t.focused());
    let mut next = focused;
    while let Some(id) = next {
        let (handler, parent) = with_tree(|t| {
            let node = t.nodes.get(id);
            let handler = node.and_then(|n| n.on_key.clone());
            (handler, node.and_then(|n| n.parent))
        });
        if handler.is_some_and(|handler| handler(event)) {
            return true;
        }
        next = parent;
    }
    if !event.pressed {
        return false;
    }
    match event.key {
        Key::Named(NamedKey::Tab) if !event.is_shortcut() && !event.modifiers.alt_key() => {
            let forward = !event.modifiers.shift_key();
            let next = with_tree(|t| t.focus_beside(forward));
            if next.is_some() {
                focus(next, true);
            }
            next.is_some()
        }
        Key::Named(NamedKey::Enter | NamedKey::Space) => {
            let click = focused.and_then(|id| with_tree(|t| t.nodes.get(id)?.on_click.clone()));
            if let Some(click) = &click
                && !event.repeat
            {
                click();
            }
            click.is_some()
        }
        _ => false,
    }
}
