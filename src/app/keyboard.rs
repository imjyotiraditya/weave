//! Keyboard input: who receives a key, and moving the focus.
//!
//! A key goes to the focused view and then to each view around it, until one
//! uses it. What is left moves the focus (Tab), clicks the focused view (Enter
//! and Space), or goes to the application.

use winit::keyboard::{Key, ModifiersState, NamedKey, NativeKey};

use crate::geometry::Rect;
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

/// What an input method is composing, shown but not yet part of the text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Preedit {
    pub text: String,
    /// The byte of `text` that the caret is before.
    pub caret: usize,
}

impl KeyEvent {
    /// Text that comes from an input method rather than a key.
    pub(crate) fn composed(text: String) -> Self {
        Self {
            key: Key::Unidentified(NativeKey::Unidentified),
            text,
            pressed: true,
            repeat: false,
            modifiers: ModifiersState::empty(),
        }
    }

    /// What it writes into a text, if anything.
    pub(crate) fn written(&self) -> Option<&str> {
        let m = self.modifiers;
        // Control and Alt together write characters on many keyboards.
        let writes = cfg!(target_os = "macos") || m.control_key() == m.alt_key();
        let printed = !self.text.is_empty() && !self.text.contains(char::is_control);
        let written = self.pressed && writes && printed && !self.is_shortcut();
        written.then_some(&*self.text)
    }

    /// Whether it went down as part of a shortcut: with Control, or with
    /// Command on a Mac.
    pub(crate) fn is_shortcut(&self) -> bool {
        let m = self.modifiers;
        let held = if cfg!(target_os = "macos") {
            m.super_key()
        } else {
            m.control_key()
        };
        self.pressed && held && !m.alt_key()
    }
}

/// Shows what an input method is composing in the focused view.
pub(crate) fn send_preedit(preedit: Preedit) {
    let show = with_tree(|t| {
        let typing = t.nodes[t.focused()?].typing.as_ref()?;
        Some(typing.on_preedit.clone())
    });
    if let Some(show) = show {
        show(preedit);
    }
}

/// Where text is being typed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TypingArea {
    /// The caret, in the window.
    pub caret: Rect,
    /// The text is not to be remembered or shown.
    pub secret: bool,
}

/// The place of the caret, if the focused view takes text.
pub(crate) fn typing_area() -> Option<TypingArea> {
    with_tree(|t| {
        let typing = t.nodes[t.focused()?].typing.as_ref()?;
        let field = &t.nodes[typing.field];
        let caret = (typing.caret)(&*field.element)?;
        Some(TypingArea {
            caret: caret.translate(t.screen_origin(typing.field)?),
            secret: typing.secret,
        })
    })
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
