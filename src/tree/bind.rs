//! Properties of nodes that follow signals.

use super::element::Element;
use super::node::Node;
use super::{Invalidate, NodeId, with_tree};
use crate::reactive::effect;
use crate::views::{IntoProp, Prop};

/// Binds a property of node `id`: applied once if static, or on every change
/// of the signals it reads if dynamic. Unchanged values invalidate nothing.
pub(crate) fn bind<T: 'static>(
    id: NodeId,
    value: impl IntoProp<T>,
    kind: Invalidate,
    apply: impl Fn(&mut Node, T) -> bool + 'static,
) {
    match value.into_prop() {
        Prop::Static(value) => with_tree(|t| t.apply(id, kind, |n| apply(n, value))),
        Prop::Dynamic(read) => effect(move || {
            let value = read();
            with_tree(|t| t.apply(id, kind, |n| apply(n, value)));
        }),
    }
}

/// Like [`bind`], for a field of the node's element of type `E`.
pub(crate) fn bind_element<E: Element, T: 'static>(
    id: NodeId,
    value: impl IntoProp<T>,
    kind: Invalidate,
    apply: impl Fn(&mut E, T) -> bool + 'static,
) {
    bind(id, value, kind, move |node, value| {
        node.element
            .downcast_mut::<E>()
            .is_some_and(|e| apply(e, value))
    });
}
