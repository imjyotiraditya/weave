//! Thin lines that separate content.

use crate::theme::theme;
use crate::tree::style::{Length, Style};
use crate::views::container;
use crate::views::{Styled, node_widget};

node_widget!(
    /// A one-pixel horizontal line across the parent.
    Divider
);

impl Default for Divider {
    fn default() -> Self {
        let node = container(Style {
            width: Length::Fill,
            height: Length::Px(1.0),
            ..Style::default()
        })
        .background(|| theme().colors.border);
        Self { node }
    }
}

node_widget!(
    /// A one-pixel vertical line down the parent.
    VerticalDivider
);

impl Default for VerticalDivider {
    fn default() -> Self {
        let node = container(Style {
            width: Length::Px(1.0),
            height: Length::Fill,
            ..Style::default()
        })
        .background(|| theme().colors.border);
        Self { node }
    }
}
