//! Buttons that show an icon.

use super::{ButtonKind, ROUND};
use crate::geometry::Corners;
use crate::graphics::image::ImageSource;
use crate::reactive::{Signal, signal};
use crate::theme::theme;
use crate::tree::style::{Align, Border, Length};
use crate::tree::{NodeId, describe_selected};
use crate::view;
use crate::views::Stack;
use crate::views::{IntoProp, View, node_view};
use crate::widgets::Icon;

/// A round button showing an icon. Giving it `selected` makes it a toggle,
/// shown in the accent colours while on.
///
/// ```no_run
/// # use whiplash::prelude::*;
/// let muted = signal(false);
/// view! {
///     IconButton("icons/mute.png", selected: muted, on_click: move || muted.update(|m| *m = !*m))
/// };
/// ```
pub struct IconButton {
    node: NodeId,
    kind: Signal<ButtonKind>,
    selected: Signal<Option<bool>>,
    icon_size: Signal<f32>,
}

node_view!(IconButton);

impl IconButton {
    /// A button that shows this icon. Give it a `description` too.
    pub fn new(icon: impl Into<ImageSource>) -> Self {
        let kind = signal(ButtonKind::Secondary);
        let selected = signal(None::<bool>);
        let icon_size = signal(theme().components.icon_button.icon_size);

        // Container, content and outline colours.
        let colors = move || {
            let c = &theme().colors;
            match selected.get() {
                Some(true) => (c.accent_soft, c.accent, c.accent),
                _ => kind.get().colors(c),
            }
        };
        let size = || Length::Px(theme().components.icon_button.size);
        let stack = view! {
            Stack(
                width: size,
                height: size,
                align: Align::Center,
                corners: || Corners::all(theme().components.icon_button.radius.unwrap_or(ROUND)),
                background: move || colors().0,
                border: move || Border::new(1.0, colors().2),
            ) {
                Icon(icon, icon_size: icon_size, tint: move || colors().1)
            }
        };
        let node = stack.node();
        describe_selected(node, selected.into_prop());
        Self {
            node,
            kind,
            selected,
            icon_size,
        }
    }

    /// Defaults to [`ButtonKind::Secondary`].
    pub fn kind(self, kind: impl IntoProp<ButtonKind>) -> Self {
        kind.into_prop().forward(self.kind);
        self
    }

    /// Makes the button a toggle, shown on or off.
    pub fn selected(self, selected: impl IntoProp<bool>) -> Self {
        selected.into_prop().map(Some).forward(self.selected);
        self
    }

    /// The icon height in logical pixels.
    pub fn icon_size(self, size: impl IntoProp<f32>) -> Self {
        size.into_prop().forward(self.icon_size);
        self
    }
}
