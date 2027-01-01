//! What a node is to those who do not see it.

use super::NodeId;
use crate::views::IntoProp;

/// What a node is where neither its element nor its handlers tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    CheckBox,
    Dialog,
    Menu,
    MenuItem,
}

/// What a screen reader cannot tell from the element of a node.
#[cfg(feature = "accessibility")]
#[derive(Default)]
pub(crate) struct Meaning {
    pub description: String,
    pub tooltip: String,
    /// Whether it is chosen, if it can be.
    pub selected: Option<bool>,
    pub kind: Option<Kind>,
}

/// Declares functions that keep a part of the [`Meaning`] of a node up to date,
/// and do nothing without the feature `accessibility`.
macro_rules! meanings {
    ($(
        $(#[$doc:meta])*
        $name:ident: $part:ident, $t:ty;
    )*) => {$(
        $(#[$doc])*
        pub(crate) fn $name(id: NodeId, value: impl IntoProp<$t>) {
            #[cfg(feature = "accessibility")]
            super::bind(id, value, super::Invalidate::Paint, |node, value| {
                super::assign(&mut node.meaning.get_or_insert_default().$part, value)
            });
            #[cfg(not(feature = "accessibility"))]
            let _ = (id, value);
        }
    )*};
}

meanings! {
    describe: description, String;
    describe_tooltip: tooltip, String;
    /// Has the node, which can be clicked, tell whether it is chosen.
    describe_selected: selected, Option<bool>;
    describe_kind: kind, Option<Kind>;
}
