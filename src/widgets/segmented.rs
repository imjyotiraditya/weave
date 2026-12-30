//! A choice among a few options shown side by side.

use crate::geometry::Corners;
use crate::reactive::Signal;
use crate::theme::theme;
use crate::tree::style::{Align, Justify, Length};
use crate::tree::{NodeId, describe_selected, with_tree};
use crate::view;
use crate::views::{IntoProp, View, node_view};
use crate::views::{Row, Text};

/// Equal buttons in a row, of which one is selected. It is bound to a signal
/// holding the selected value and fills the width it is given.
///
/// ```
/// # use whiplash::prelude::*;
/// let speed = signal(1);
/// view! { Segmented(speed, options: [(1, "Slow"), (2, "Fast")]) };
/// ```
pub struct Segmented<T: 'static> {
    node: NodeId,
    selected: Signal<T>,
}

node_view!(Segmented<T: 'static>);

impl<T: Copy + PartialEq + 'static> Segmented<T> {
    /// A control that shows and changes `selected`.
    pub fn new(selected: Signal<T>) -> Self {
        let row = view! { Row(width: Length::Fill, gap: 8) };
        Self {
            node: row.node(),
            selected,
        }
    }

    /// Adds a button for each value, with its label.
    pub fn options(self, options: impl IntoIterator<Item = (T, &'static str)>) -> Self {
        for (value, label) in options {
            let button = segment(self.selected, value, label).node();
            with_tree(|t| t.append(self.node, button));
        }
        self
    }
}

fn segment<T: Copy + PartialEq + 'static>(
    selected: Signal<T>,
    value: T,
    label: &'static str,
) -> impl View {
    let colors = move || {
        let c = &theme().colors;
        if selected.get() == value {
            (c.accent, c.on_accent)
        } else {
            (c.surface_sunken, c.text)
        }
    };
    let button = view! {
        Row(
            weight: 1,
            height: || Length::Px(theme().components.button.height),
            align: Align::Center,
            justify: Justify::Center,
            corners: || Corners::all(theme().components.button.radius),
            background: move || colors().0,
            on_click: move || selected.set(value),
        ) {
            Text(
                label,
                style: || theme().components.button.label,
                color: move || colors().1,
                max_lines: 1,
            )
        }
    }
    .node();
    let is_selected = move || Some(selected.get() == value);
    describe_selected(button, is_selected.into_prop());
    button
}
