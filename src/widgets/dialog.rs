//! Questions and messages above the rest of the interface.

use std::rc::Rc;

use crate::color::Color;
use crate::reactive::{Signal, signal};
use crate::theme::theme;
use crate::tree::style::Align;
use crate::tree::{Kind, NodeId, describe_kind, with_tree};
use crate::views::layer::{Layer, layer};
use crate::views::{Container, Styled, View};
use crate::widgets::Card;

/// Space kept between a dialog and the edges of the window.
const MARGIN: f32 = 24.0;
const MAX_WIDTH: f32 = 480.0;
/// How strongly what is below is darkened.
const SHADE: f32 = 0.4;

/// A card in the middle of the window, above everything else. Nothing below it
/// can be used while it exists.
///
/// Show it with `if`. It can be written anywhere and takes up no space there:
///
/// ```
/// # use whiplash::prelude::*;
/// # let items = signal(vec![1, 2]);
/// let asking = signal(false);
/// view! {
///     Column {
///         Button("Delete all", on_click: move || asking.set(true))
///         if asking.get() {
///             Dialog(on_close: move || asking.set(false)) {
///                 Text("Delete all items?", style: TextRole::Title)
///                 Row(gap: 8) {
///                     Button("Delete", on_click: move || { items.set(vec![]); asking.set(false) })
///                     Button("Keep", on_click: move || asking.set(false))
///                 }
///             }
///         }
///     }
/// };
/// ```
///
/// The properties that all views share apply to the card.
pub struct Dialog {
    place: NodeId,
    card: NodeId,
    close: Signal<Option<Rc<dyn Fn()>>>,
}

impl Default for Dialog {
    fn default() -> Self {
        let close = signal(None::<Rc<dyn Fn()>>);
        let Layer { place, node, .. } = layer(Rc::new(move || {
            if let Some(close) = close.get_untracked() {
                close();
            }
        }));
        node.padding(MARGIN)
            .align(Align::Center)
            .background(|| theme().colors.shadow.with_opacity(SHADE));
        let card = Card::new()
            .max_width(MAX_WIDTH)
            .elevation(12.0)
            // Keeps presses on the card from the layer around it.
            .on_pointer(|_| {})
            .highlight(Color::TRANSPARENT)
            .node();
        describe_kind(card, Kind::Dialog);
        with_tree(|t| t.append(node, card));
        Self { place, card, close }
    }
}

impl Dialog {
    /// An empty dialog.
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs when Escape or the space around the card is pressed. Without it the
    /// dialog has to be answered.
    pub fn on_close(self, f: impl Fn() + 'static) -> Self {
        self.close.set(Some(Rc::new(f)));
        self
    }
}

impl View for Dialog {
    fn node(self) -> NodeId {
        self.place
    }
}

impl Styled for Dialog {
    fn change(self, change: impl FnOnce(NodeId) + 'static) -> Self {
        change(self.card);
        self
    }
}

impl Container for Dialog {
    fn child(self, child: impl View) -> Self {
        crate::views::append(self.card, child);
        self
    }
}
