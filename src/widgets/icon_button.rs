//! Buttons that show an icon.

use super::{ButtonKind, ROUND, enabled_opacity, gated};
use crate::geometry::Corners;
use crate::graphics::image::ImageSource;
use crate::reactive::{Signal, signal};
use crate::theme::theme;
use crate::tree::NodeId;
use crate::tree::style::{Align, Border, Length};
use crate::view;
use crate::views::Stack;
use crate::views::{IntoProp, Styled, View, node_view};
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
    enabled: Signal<bool>,
    icon_size: Signal<f32>,
}

node_view!(IconButton);

impl IconButton {
    pub fn new(icon: impl Into<ImageSource>) -> Self {
        let kind = signal(ButtonKind::Secondary);
        let selected = signal(None::<bool>);
        let enabled = signal(true);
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
                opacity: enabled_opacity(enabled),
            ) {
                Icon(icon, icon_size: icon_size, tint: move || colors().1)
            }
        };
        Self {
            node: stack.node(),
            kind,
            selected,
            enabled,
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

    /// A disabled button is faded and ignores clicks.
    pub fn enabled(self, enabled: impl IntoProp<bool>) -> Self {
        enabled.into_prop().forward(self.enabled);
        self
    }

    /// The icon height in logical pixels.
    pub fn icon_size(self, size: impl IntoProp<f32>) -> Self {
        size.into_prop().forward(self.icon_size);
        self
    }

    /// Runs `f` when the button is clicked while enabled.
    pub fn on_click(self, f: impl Fn() + 'static) -> Self {
        let handler = gated(self.enabled, f);
        Styled::on_click(self, handler)
    }
}
