//! Rows, columns, stacks and spacers.

use crate::tree::element::Empty;
use crate::tree::style::{Layout, Style};
use crate::tree::{NodeId, Tree};
use crate::views::{node_container, node_widget};

/// Creates a node that draws nothing itself.
pub(crate) fn container(style: Style) -> NodeId {
    Tree::create(Box::new(Empty), style)
}

/// Declares a container whose only difference from the others is its layout.
macro_rules! layout_container {
    ($(#[$doc:meta])* $name:ident, $layout:expr) => {
        node_widget!($(#[$doc])* $name);

        impl Default for $name {
            fn default() -> Self {
                Self {
                    node: container(Style {
                        layout: $layout,
                        ..Style::default()
                    }),
                }
            }
        }

        node_container!($name);

        impl $name {
            /// An empty container.
            pub fn new() -> Self {
                Self::default()
            }
        }
    };
}

layout_container!(
    /// Children side by side, in reading direction.
    ///
    /// Children with a `weight` share the width left after the others are
    /// measured; `justify` places them along the row and `align` across it.
    Row,
    Layout::Row
);

layout_container!(
    /// Children one below the other.
    ///
    /// Children with a `weight` share the height left after the others are
    /// measured; `justify` places them along the column and `align` across it.
    Column,
    Layout::Column
);

layout_container!(
    /// Children on top of each other, later ones above, positioned by `align`.
    Stack,
    Layout::Stack
);

layout_container!(
    /// A group of children without a box of its own: they are laid out as
    /// children of the fragment's parent.
    Fragment,
    Layout::Contents
);

node_widget!(
    /// Takes up the free space along its parent's axis.
    Spacer
);

impl Default for Spacer {
    fn default() -> Self {
        Self {
            node: container(Style {
                weight: 1.0,
                ..Style::default()
            }),
        }
    }
}
