//! Which node the keyboard goes to.

use std::rc::Rc;

use super::node::FocusHandler;
use super::style::Layout;
use super::{NodeId, Tree, assign, with_tree};
use crate::geometry::Rect;

/// Space left around a node that is scrolled into view.
const REVEAL_MARGIN: f32 = 8.0;

struct Request {
    id: NodeId,
    focused: bool,
    /// Show where the focus is.
    ring: bool,
}

/// The focused node and what is still to be done about it.
#[derive(Default)]
pub(crate) struct Focus {
    pub node: Option<NodeId>,
    /// A node to give the focus to, or to take it from, once the tree is built.
    request: Option<Request>,
    /// A node to scroll into view once its place is known.
    reveal: Option<NodeId>,
}

impl Tree {
    /// Gives the focus to `id`, or takes it away, before the next frame.
    pub fn request_focus(&mut self, id: NodeId, focused: bool) {
        self.focus.request = Some(Request {
            id,
            focused,
            ring: false,
        });
        self.frame_requested = true;
    }

    /// Like [`request_focus`](Self::request_focus), showing it if `ring`.
    pub fn return_focus(&mut self, id: NodeId, ring: bool) {
        self.focus.request = Some(Request {
            id,
            focused: true,
            ring,
        });
        self.frame_requested = true;
    }

    /// Takes the focus from the node that has it, or is about to. Returns that
    /// node and whether it shows the focus.
    pub fn take_focus(&mut self) -> Option<(NodeId, bool)> {
        let waiting = self.focus.request.take().filter(|request| request.focused);
        let node = self.focus.node;
        if let Some(focused) = node {
            self.request_focus(focused, false);
        }
        match waiting {
            Some(request) => Some((request.id, request.ring)),
            None => node.map(|id| (id, self.nodes[id].focus_ring)),
        }
    }

    /// The first node in `id` that takes the focus.
    pub fn first_focusable(&self, id: NodeId) -> Option<NodeId> {
        let node = &self.nodes[id];
        if !node.style.enabled {
            return None;
        }
        if node.takes_focus() {
            return Some(id);
        }
        let mut children = node.children.iter();
        children.find_map(|&child| self.first_focusable(child))
    }

    /// Whether a focus request or a node to scroll to is waiting.
    pub fn focus_is_settled(&self) -> bool {
        self.focus.request.is_none() && self.focus.reveal.is_none()
    }

    /// Scrolls the caret of `id` into view once it is laid out.
    pub fn request_reveal(&mut self, id: NodeId) {
        self.focus.reveal = Some(id);
        self.frame_requested = true;
    }

    /// The caret of the text that is typed into `id`, before scrolling.
    fn caret(&self, id: NodeId) -> Option<Rect> {
        let typing = self.nodes[id].typing.as_ref()?;
        let field = self.nodes.get(typing.field)?;
        let area = (typing.area)(&*field.element)?;
        Some(area.caret.translate(field.rect.origin))
    }

    /// Scrolls every container that the node to be shown is in, and the node
    /// itself to its caret.
    pub fn reveal_focus(&mut self) {
        let Some(id) = self.focus.reveal.take() else {
            return;
        };
        let Some(node) = self.nodes.get(id) else {
            return;
        };
        let whole = node.rect;
        let caret = self.caret(id).unwrap_or(whole);
        let mut next = Some(id);
        while let Some(parent) = next {
            let node = &self.nodes[parent];
            next = node.parent;
            if !node.style.scroll {
                continue;
            }
            let fits = whole.height() <= node.size.height && whole.width() <= node.size.width;
            let rect = if fits && parent != id { whole } else { caret };
            let length = node.scroll_length(rect.size);
            let view = node.scroll_length(node.size);
            let start = node.along_scroll(rect.center() - node.rect.center());
            let start = start + (view - length) / 2.0;
            let now = node.scrolled();
            // The start stays in view if both ends do not fit.
            let least = start + length + REVEAL_MARGIN - view;
            let along = now.max(least).min(start - REVEAL_MARGIN);
            if along != now {
                self.scroll_to(parent, along);
            }
        }
    }

    /// Whether `id` and everything around it is enabled.
    pub fn is_enabled(&self, id: NodeId) -> bool {
        let mut next = Some(id);
        while let Some(node) = next.and_then(|id| self.nodes.get(id)) {
            if !node.style.enabled {
                return false;
            }
            next = node.parent;
        }
        true
    }

    /// The focused node, unless it is disabled.
    pub fn focused(&self) -> Option<NodeId> {
        self.focus.node.filter(|&id| self.is_enabled(id))
    }

    /// The node that follows the focused one, or comes before it, in the order
    /// they are written. After the last one comes the first.
    pub fn focus_beside(&self, forward: bool) -> Option<NodeId> {
        let mut order = Vec::new();
        self.push_focusable(self.front()?, &mut order);
        let at = order.iter().position(|&id| Some(id) == self.focus.node);
        let last = order.len().checked_sub(1)?;
        let next = match (at, forward) {
            (None, true) => 0,
            (None, false) => last,
            (Some(at), true) if at == last => 0,
            (Some(at), true) => at + 1,
            (Some(at), false) => at.checked_sub(1).unwrap_or(last),
        };
        Some(order[next])
    }

    fn push_focusable(&self, id: NodeId, order: &mut Vec<NodeId>) {
        let node = &self.nodes[id];
        let empty = node.style.layout != Layout::Contents && node.rect.is_empty();
        if !node.style.enabled || node.style.opacity == 0.0 || empty {
            return;
        }
        if node.takes_focus() {
            order.push(id);
        }
        for &child in &node.children {
            self.push_focusable(child, order);
        }
    }

    /// Moves the focus and returns the handlers to tell.
    fn move_focus(&mut self, to: Option<NodeId>, ring: bool) -> Vec<(FocusHandler, bool)> {
        let from = std::mem::replace(&mut self.focus.node, to);
        for (id, on) in [(from, false), (to, ring)] {
            if let Some(id) = id {
                self.set_ring(id, on);
            }
        }
        if from == to {
            return Vec::new();
        }
        self.focus.reveal = to;
        self.frame_requested = true;
        let handler = |(id, on): (Option<NodeId>, bool)| {
            let handler = self.nodes.get(id?)?.on_focus.as_ref()?;
            Some((Rc::clone(handler), on))
        };
        [(from, false), (to, true)]
            .into_iter()
            .filter_map(handler)
            .collect()
    }

    fn set_ring(&mut self, id: NodeId, on: bool) {
        let Some(node) = self.nodes.get_mut(id) else {
            return;
        };
        if assign(&mut node.focus_ring, on) {
            self.mark_paint(id);
            self.mark_bounds(Some(id));
        }
    }
}

/// Gives the focus to a node, or to none. `ring` shows where it is, which only
/// helps those who use the keyboard.
pub(crate) fn focus(to: Option<NodeId>, ring: bool) {
    for (handler, focused) in with_tree(|t| t.move_focus(to, ring)) {
        handler(focused);
    }
}

/// Carries out the latest request.
pub(crate) fn apply_focus_request() {
    let target = with_tree(|t| {
        let Request { id, focused, ring } = t.focus.request.take()?;
        match focused {
            true if t.nodes.contains_key(id) => Some((Some(id), ring)),
            false if t.focus.node == Some(id) => Some((None, false)),
            _ => None,
        }
    });
    if let Some((target, ring)) = target {
        focus(target, ring);
    }
}
