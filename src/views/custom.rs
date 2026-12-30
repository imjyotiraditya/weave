//! A node drawn by an application-defined [`Element`].

use std::marker::PhantomData;

use crate::tree::element::Element;
use crate::tree::style::Style;
use crate::tree::{Invalidate, NodeId, Tree, bind_element};
use crate::views::{IntoProp, node_view};

/// Wraps a custom [`Element`] so it can be placed and styled like any view.
pub struct Custom<E> {
    node: NodeId,
    _element: PhantomData<fn() -> E>,
}

node_view!(Custom<E>);

impl<E: Element> Custom<E> {
    /// A view that `element` measures and draws.
    pub fn new(element: E) -> Self {
        Self {
            node: Tree::create(Box::new(element), Style::default()),
            _element: PhantomData,
        }
    }

    /// Feeds `value` into the element with `apply`, which returns whether
    /// anything changed. A change repaints the node.
    pub fn bind_paint<T: 'static>(
        self,
        value: impl IntoProp<T>,
        apply: impl Fn(&mut E, T) -> bool + 'static,
    ) -> Self {
        bind_element(self.node, value.into_prop(), Invalidate::Paint, apply);
        self
    }

    /// Like [`bind_paint`](Self::bind_paint), for values that change the
    /// element's measured size.
    pub fn bind_layout<T: 'static>(
        self,
        value: impl IntoProp<T>,
        apply: impl Fn(&mut E, T) -> bool + 'static,
    ) -> Self {
        bind_element(self.node, value.into_prop(), Invalidate::Layout, apply);
        self
    }
}
