//! A choice among options in a list that opens.

use std::rc::Rc;

use crate::geometry::{Corners, Point};
use crate::graphics::paint::PaintContext;
use crate::reactive::{Signal, signal};
use crate::theme::theme;
use crate::tree::style::{Align, Border, Length};
use crate::tree::{NodeId, describe_selected, with_tree};
use crate::view;
use crate::views::layer::popup;
use crate::views::{Canvas, Prop, Row, Styled, Text, View, node_view};
use crate::widgets::menu;

/// A field that shows the selected option and opens a list to pick another. It is
/// bound to a signal holding the selected value and fills the width it is given.
///
/// ```
/// # use whiplash::prelude::*;
/// let output = signal(1);
/// view! { Select(output, options: [(1, "Speakers"), (2, "Headphones")]) };
/// ```
///
/// With the keyboard Enter opens the list, the arrow keys move through it and
/// Escape closes it.
pub struct Select<T: 'static> {
    node: NodeId,
    options: Signal<Vec<(T, String)>>,
}

node_view!(Select<T: 'static>);

impl<T: Copy + PartialEq + 'static> Select<T> {
    /// A field that shows and changes `selected`.
    pub fn new(selected: Signal<T>) -> Self {
        let options = signal(Vec::<(T, String)>::new());
        let open = signal(false);
        let label = move || {
            let now = selected.get();
            options.with(|options| {
                let option = options.iter().find(|(value, _)| *value == now);
                option.map(|(_, label)| label.clone()).unwrap_or_default()
            })
        };
        let field = view! {
            Row(
                width: Length::Fill,
                height: || Length::Px(theme().components.text_input.height),
                gap: 8,
                align: Align::Center,
                padding_horizontal: || theme().components.text_input.padding_x,
                corners: || Corners::all(theme().components.text_input.radius),
                background: || theme().colors.surface,
                border: || Border::new(1.0, theme().colors.border_strong),
                on_click: move || open.set(true),
            ) {
                Text(label, style: || theme().components.text_input.text, max_lines: 1, weight: 1)
                Canvas((), |cx, ()| arrow(cx), width: 12, height: 12)
            }
        };
        let node = field.node();
        let list = view! {
            if open.get() {
                (open_list(node, options, selected, open))
            }
        };
        crate::views::append(node, list);
        Self { node, options }
    }

    /// The values to choose from, each with its label.
    pub fn options<L: Into<String>>(self, options: impl IntoIterator<Item = (T, L)>) -> Self {
        let options = options.into_iter();
        self.options.set(
            options
                .map(|(value, label)| (value, label.into()))
                .collect(),
        );
        self
    }
}

fn arrow(cx: &mut PaintContext<'_>) {
    let (c, color) = (cx.bounds().center(), cx.theme().colors.text_muted);
    let at = |x: f32, y: f32| Point::new(c.x + x, c.y + y);
    cx.line(&[at(-4.5, -2.0), at(0.0, 2.5), at(4.5, -2.0)], 1.5, color);
}

/// Opens the list, at least as wide as `field`.
fn open_list<T: Copy + PartialEq + 'static>(
    field: NodeId,
    options: Signal<Vec<(T, String)>>,
    selected: Signal<T>,
    open: Signal<bool>,
) -> NodeId {
    let close = move || open.set(false);
    let width = with_tree(|t| t.nodes[field].size.width);
    let list = menu::list().min_width(width).node();
    let layer = popup(Rc::new(close), list);
    let now = selected.get_untracked();
    for (value, label) in options.get_untracked() {
        let chosen = value == now;
        let row = menu::row(label, chosen).on_click(move || {
            selected.set(value);
            close();
        });
        let row = row.node();
        describe_selected(row, Prop::Static(Some(chosen)));
        if chosen {
            with_tree(|t| t.return_focus(row, layer.by_keyboard));
        }
        crate::views::append(list, row);
    }
    layer.place
}
