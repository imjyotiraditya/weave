//! Compact selectable labels.

use crate::geometry::Corners;
use crate::graphics::image::ImageSource;
use crate::reactive::{Signal, signal};
use crate::theme::theme;
use crate::tree::style::{Align, Border, Length};
use crate::tree::{NodeId, describe_selected, with_tree};
use crate::view;
use crate::views::{Fragment, Row, Text};
use crate::views::{IntoProp, View, node_view};
use crate::widgets::Icon;

/// A compact label that can be selected, used for filters and options.
/// Selected chips take the accent colour; the rest stay neutral.
///
/// ```
/// # use whiplash::prelude::*;
/// let sport = signal(false);
/// view! { Chip("Sport", selected: sport, on_click: move || sport.update(|s| *s = !*s)) };
/// ```
pub struct Chip {
    node: NodeId,
    /// Holds the optional leading icon.
    leading: NodeId,
    selected: Signal<bool>,
}

node_view!(Chip);

impl Chip {
    /// A chip with this label.
    pub fn new(label: impl IntoProp<String>) -> Self {
        let selected = signal(false);
        // Container, content and outline colours.
        let colors = move || {
            let c = &theme().colors;
            if selected.get() {
                (c.accent_soft, c.accent, c.accent)
            } else {
                (c.surface, c.text, c.border)
            }
        };
        let leading = view! { Fragment() }.node();
        let row = view! {
            Row(
                height: || Length::Px(theme().components.chip.height),
                padding_horizontal: || theme().components.chip.padding_x,
                gap: || theme().components.chip.gap,
                align: Align::Center,
                corners: || Corners::all(theme().components.chip.radius),
                background: move || colors().0,
                border: move || Border::new(1.0, colors().2),
            ) {
                (leading)
                Text(
                    label,
                    style: || theme().components.chip.label,
                    color: move || colors().1,
                    max_lines: 1,
                )
            }
        };
        let node = row.node();
        describe_selected(node, (move || Some(selected.get())).into_prop());
        Self {
            node,
            leading,
            selected,
        }
    }

    /// Whether it is shown as chosen.
    pub fn selected(self, selected: impl IntoProp<bool>) -> Self {
        selected.into_prop().forward(self.selected);
        self
    }

    /// An icon before the label, coloured like it.
    pub fn leading_icon(self, icon: impl Into<ImageSource>) -> Self {
        let selected = self.selected;
        let tint = move || {
            let c = &theme().colors;
            if selected.get() {
                c.accent
            } else {
                c.text_muted
            }
        };
        let glyph = view! {
            Icon(icon, icon_size: || theme().components.chip.icon_size, tint: tint)
        };
        let (slot, glyph) = (self.leading, glyph.node());
        with_tree(|t| t.append(slot, glyph));
        self
    }
}

impl Default for Chip {
    fn default() -> Self {
        Self::new("")
    }
}
