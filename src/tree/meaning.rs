//! What a node is to those who do not see it.

use super::NodeId;
use crate::views::Prop;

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

#[cfg(feature = "accessibility")]
fn follow<T: PartialEq + 'static>(id: NodeId, value: Prop<T>, slot: fn(&mut Meaning) -> &mut T) {
    super::bind(id, value, super::Invalidate::Paint, move |node, value| {
        super::assign(slot(node.meaning.get_or_insert_default()), value)
    });
}

pub(crate) fn describe(id: NodeId, description: Prop<String>) {
    #[cfg(feature = "accessibility")]
    follow(id, description, |meaning| &mut meaning.description);
    #[cfg(not(feature = "accessibility"))]
    let _ = (id, description);
}

pub(crate) fn describe_tooltip(id: NodeId, text: Prop<String>) {
    #[cfg(feature = "accessibility")]
    follow(id, text, |meaning| &mut meaning.tooltip);
    #[cfg(not(feature = "accessibility"))]
    let _ = (id, text);
}

/// Has the node, which can be clicked, tell whether it is chosen.
pub(crate) fn describe_selected(id: NodeId, selected: Prop<Option<bool>>) {
    #[cfg(feature = "accessibility")]
    follow(id, selected, |meaning| &mut meaning.selected);
    #[cfg(not(feature = "accessibility"))]
    let _ = (id, selected);
}

pub(crate) fn describe_kind(id: NodeId, kind: Kind) {
    #[cfg(feature = "accessibility")]
    follow(id, Prop::Static(Some(kind)), |meaning| &mut meaning.kind);
    #[cfg(not(feature = "accessibility"))]
    let _ = (id, kind);
}
