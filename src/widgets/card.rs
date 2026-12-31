//! Containers that group related content on a surface.

use crate::theme::theme;
use crate::tree::style::{Border, Style};
use crate::views::container;
use crate::views::{Styled, node_container, node_widget};

node_widget!(
    /// A column on the surface colour, one step off the background, with a
    /// hairline outline and rounded corners.
    ///
    /// Padding and the gap between children come from the theme; override
    /// either like any other property.
    ///
    /// ```
    /// # use ruthless::prelude::*;
    /// view! {
    ///     Card {
    ///         Text("Battery", style: TextRole::Title)
    ///         Text("82%, 240 km left")
    ///     }
    /// };
    /// ```
    Card
);

impl Default for Card {
    fn default() -> Self {
        // Spacing is read once, so a padding or gap the caller sets is never
        // overwritten by a later theme change; colours follow the theme.
        let tokens = theme().components.card.clone();
        let node = container(Style::default())
            .padding(tokens.padding)
            .gap(tokens.gap)
            .background(|| theme().colors.surface)
            .border(|| Border::new(1.0, theme().colors.border))
            .corners(|| theme().components.card.radius.into())
            .clip(true);
        Self { node }
    }
}

node_container!(Card);

impl Card {
    /// An empty card.
    pub fn new() -> Self {
        Self::default()
    }
}
