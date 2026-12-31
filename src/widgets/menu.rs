//! Lists of actions that open beside a view.

use std::rc::Rc;

use crate::color::Color;
use crate::geometry::Corners;
use crate::reactive::{Signal, signal};
use crate::theme::theme;
use crate::tree::style::{Align, Border, Length};
use crate::tree::{Kind, NodeId, describe_kind, with_tree};
use crate::view;
use crate::views::layer::{Layer, dismiss_front, popup};
use crate::views::{Container, IntoProp, Row, Scroll, Styled, Text, View, node_view};

/// Space around the rows, enough to show which has the focus.
const INSET: f32 = 6.0;
const MIN_WIDTH: f32 = 120.0;

/// A list of actions that opens beside the view it is written in: below it, or
/// above where there is more room.
///
/// Show it with `if`. Choosing an item closes it, as do Escape and a press
/// beside it, by running `on_close`:
///
/// ```
/// # use ruthless::prelude::*;
/// # let items = signal(vec![1, 2]);
/// let open = signal(false);
/// view! {
///     Stack {
///         Button("Edit", on_click: move || open.set(true))
///         if open.get() {
///             Menu(on_close: move || open.set(false)) {
///                 MenuItem("Add", on_click: move || items.update(|items| items.push(3)))
///                 Divider()
///                 MenuItem("Delete all", on_click: move || items.set(vec![]))
///             }
///         }
///     }
/// };
/// ```
///
/// With the keyboard the arrow keys move through it. It is as wide as its widest
/// item. The properties that all views share apply to the list.
pub struct Menu {
    layer: Layer,
    list: NodeId,
    close: Signal<Option<Rc<dyn Fn()>>>,
}

impl Default for Menu {
    fn default() -> Self {
        let close = signal(None::<Rc<dyn Fn()>>);
        let list = list().min_width(MIN_WIDTH).node();
        describe_kind(list, Kind::Menu);
        let dismiss = move || {
            if let Some(close) = close.get_untracked() {
                close();
            }
        };
        let layer = popup(Rc::new(dismiss), list);
        Self { layer, list, close }
    }
}

impl Menu {
    /// An empty menu.
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs when the menu is to close.
    pub fn on_close(self, f: impl Fn() + 'static) -> Self {
        self.close.set(Some(Rc::new(f)));
        self
    }
}

impl View for Menu {
    fn node(self) -> NodeId {
        if self.layer.by_keyboard {
            with_tree(|t| {
                if let Some(first) = t.first_focusable(self.list) {
                    t.return_focus(first, true);
                }
            });
        }
        self.layer.place
    }
}

impl Styled for Menu {
    fn change(self, change: impl FnOnce(NodeId) + 'static) -> Self {
        change(self.list);
        self
    }
}

impl Container for Menu {
    fn child(self, child: impl View) -> Self {
        crate::views::append(self.list, child);
        self
    }
}

/// An action in a [`Menu`].
pub struct MenuItem {
    node: NodeId,
}

node_view!(MenuItem);

impl MenuItem {
    /// An item with this label.
    pub fn new(label: impl IntoProp<String>) -> Self {
        let node = row(label, false).node();
        describe_kind(node, Kind::MenuItem);
        Self { node }
    }

    /// Runs `f` when the item is chosen, after the menu has closed.
    pub fn on_click(self, f: impl Fn() + 'static) -> Self {
        Styled::on_click(self, move || {
            dismiss_front();
            f();
        })
    }
}

impl Default for MenuItem {
    fn default() -> Self {
        Self::new("")
    }
}

/// The surface that rows are listed on.
pub(super) fn list() -> Scroll {
    view! {
        Scroll(
            padding: INSET,
            corners: || Corners::all(theme().components.text_input.radius),
            background: || theme().colors.surface,
            border: || Border::new(1.0, theme().colors.border),
        )
    }
}

/// A row of such a list. `chosen` marks the current one.
pub(super) fn row(label: impl IntoProp<String>, chosen: bool) -> Row {
    view! {
        Row(
            width: Length::Fill,
            height: || Length::Px(theme().components.text_input.height),
            align: Align::Center,
            padding_horizontal: || theme().components.text_input.padding_x - INSET,
            corners: || Corners::all(theme().components.text_input.radius - INSET),
            background: move || {
                if chosen { theme().colors.accent_soft } else { Color::TRANSPARENT }
            },
        ) {
            Text(
                label,
                style: || theme().components.text_input.text,
                color: move || {
                    let c = &theme().colors;
                    if chosen { c.accent } else { c.text }
                },
                max_lines: 1,
            )
        }
    }
}
