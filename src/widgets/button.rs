//! Labelled buttons.

use crate::color::Color;
use crate::geometry::Corners;
use crate::reactive::{Signal, signal};
use crate::theme::{Palette, theme};
use crate::tree::NodeId;
use crate::tree::style::{Align, Border, Justify, Length};
use crate::view;
use crate::views::{IntoProp, Prop, Row, Styled, Text, View, node_view};

/// The two button styles. Shared by [`Button`] and
/// [`IconButton`](crate::IconButton).
///
/// Give each view one primary button, for its main action; everything else
/// is secondary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonKind {
    /// Filled with the accent colour.
    #[default]
    Primary,
    /// The surface colour with a hairline outline.
    Secondary,
}

impl ButtonKind {
    /// Container, content and outline colours.
    pub(crate) fn colors(self, c: &Palette) -> (Color, Color, Color) {
        match self {
            Self::Primary => (c.accent, c.on_accent, Color::TRANSPARENT),
            Self::Secondary => (c.surface, c.text, c.border_strong),
        }
    }
}

impl IntoProp<ButtonKind> for ButtonKind {
    fn into_prop(self) -> Prop<ButtonKind> {
        Prop::Static(self)
    }
}

/// A button with a text label.
///
/// ```
/// # use ruthless::prelude::*;
/// # let saved = signal(false);
/// view! {
///     Row(gap: 8) {
///         Button("Save", on_click: move || saved.set(true))
///         Button("Undo", kind: ButtonKind::Secondary, enabled: saved,
///                on_click: move || saved.set(false))
///     }
/// };
/// ```
pub struct Button {
    node: NodeId,
    kind: Signal<ButtonKind>,
}

node_view!(Button);

impl Button {
    /// A button with this label.
    pub fn new(label: impl IntoProp<String>) -> Self {
        let kind = signal(ButtonKind::Primary);
        let colors = move || kind.get().colors(&theme().colors);
        let row = face(label, move || {
            let (background, content, _) = colors();
            (background, content)
        })
        .padding_horizontal(|| theme().components.button.padding_x)
        .border(move || Border::new(1.0, colors().2));
        Self {
            node: row.node(),
            kind,
        }
    }

    /// Defaults to [`ButtonKind::Primary`].
    pub fn kind(self, kind: impl IntoProp<ButtonKind>) -> Self {
        kind.into_prop().forward(self.kind);
        self
    }
}

impl Default for Button {
    fn default() -> Self {
        Self::new("")
    }
}

/// A button without an outline, in these container and content colours.
pub(super) fn face(
    label: impl IntoProp<String>,
    colors: impl Fn() -> (Color, Color) + Copy + 'static,
) -> Row {
    view! {
        Row(
            height: || Length::Px(theme().components.button.height),
            align: Align::Center,
            justify: Justify::Center,
            corners: || Corners::all(theme().components.button.radius),
            background: move || colors().0,
        ) {
            Text(
                label,
                style: || theme().components.button.label,
                color: move || colors().1,
                max_lines: 1,
            )
        }
    }
}
