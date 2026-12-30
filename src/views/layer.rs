//! What shows above everything else in the window.

use std::rc::Rc;

use winit::keyboard::{Key, NamedKey};

use super::{Fragment, Styled, View, container};
use crate::app::input::PointerPhase;
use crate::app::keyboard::KeyEvent;
use crate::color::Color;
use crate::geometry::Point;
use crate::reactive::on_cleanup;
use crate::tree::style::{Layout, Length, Style};
use crate::tree::{NodeId, OpenLayer, Popup, focus, with_tree};

/// A node over the whole window that keeps the pointer and the keyboard from
/// everything below. It exists as long as the scope it was made in, and then
/// gives the focus back.
pub(crate) struct Layer {
    /// Stands where the view was written, and takes up no space there.
    pub place: NodeId,
    pub node: NodeId,
    /// Whether it was opened with the keyboard.
    pub by_keyboard: bool,
}

/// Opens a layer. `dismiss` runs when the pointer goes down beside its content
/// and when Escape is pressed.
pub(crate) fn layer(dismiss: Rc<dyn Fn()>) -> Layer {
    open(dismiss, None)
}

/// Opens a layer with `content` beside the view that the place of the layer is
/// put in. The arrow keys move the focus through the content.
pub(crate) fn popup(dismiss: Rc<dyn Fn()>, content: impl Styled + View) -> Layer {
    let content = content
        .offset(Point::ZERO)
        .elevation(8.0)
        .highlight(Color::TRANSPARENT)
        // Keeps presses on the content from the layer around it.
        .on_pointer(|_| {})
        .on_key(move_through);
    open(dismiss, Some(content.node()))
}

fn open(dismiss: Rc<dyn Fn()>, content: Option<NodeId>) -> Layer {
    let place = Fragment::new().node();
    let node = container(Style {
        layout: Layout::Stack,
        width: Length::Fill,
        height: Length::Fill,
        highlight: Some(Color::TRANSPARENT),
        ..Style::default()
    });
    node.on_pointer(|event| {
        if event.phase == PointerPhase::Up {
            dismiss_front();
        }
    })
    .on_key(|event| {
        let escape = event.pressed && event.key == Key::Named(NamedKey::Escape);
        if escape {
            dismiss_front();
        }
        escape
    });
    let before = with_tree(|t| {
        if let Some(content) = content {
            t.append(node, content);
            let beside = place;
            t.popups.push(Popup { content, beside });
        }
        let keys = content.unwrap_or(node);
        t.open_layer(OpenLayer {
            node,
            dismiss,
            keys,
        })
    });
    if let Some((focused, ring)) = before {
        on_cleanup(move || with_tree(|t| t.return_focus(focused, ring)));
    }
    Layer {
        place,
        node,
        by_keyboard: before.is_some_and(|(_, ring)| ring),
    }
}

/// Closes the topmost layer, the only one that can be used.
pub(crate) fn dismiss_front() {
    let dismiss = with_tree(|t| Some(Rc::clone(&t.layers.last()?.dismiss)));
    if let Some(dismiss) = dismiss {
        dismiss();
    }
}

/// Moves the focus with the arrow keys.
fn move_through(event: &KeyEvent) -> bool {
    let forward = match event.key {
        _ if !event.pressed => return false,
        Key::Named(NamedKey::ArrowDown) => true,
        Key::Named(NamedKey::ArrowUp) => false,
        _ => return false,
    };
    focus(with_tree(|t| t.focus_beside(forward)), true);
    true
}
