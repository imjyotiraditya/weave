//! What shows above everything else in the window.

use std::rc::Rc;

use winit::keyboard::{Key, NamedKey};

use super::{Fragment, Styled, View, container};
use crate::app::input::PointerPhase;
use crate::color::Color;
use crate::reactive::on_cleanup;
use crate::tree::style::{Layout, Length, Style};
use crate::tree::{NodeId, with_tree};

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
    let place = Fragment::new().node();
    let node = container(Style {
        layout: Layout::Stack,
        width: Length::Fill,
        height: Length::Fill,
        highlight: Some(Color::TRANSPARENT),
        ..Style::default()
    });
    let on_escape = Rc::clone(&dismiss);
    node.on_pointer(move |event| {
        if event.phase == PointerPhase::Up {
            dismiss();
        }
    })
    .on_key(move |event| {
        let escape = event.pressed && event.key == Key::Named(NamedKey::Escape);
        if escape {
            on_escape();
        }
        escape
    });
    let before = with_tree(|t| t.open_layer(node));
    if let Some((focused, ring)) = before {
        on_cleanup(move || with_tree(|t| t.return_focus(focused, ring)));
    }
    Layer {
        place,
        node,
        by_keyboard: before.is_some_and(|(_, ring)| ring),
    }
}
