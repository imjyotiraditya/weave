//! The retained node tree and its invalidation state.
//!
//! A write to a bound property invalidates one node: either its paint, or its
//! layout, which also marks its ancestors for re-measurement. A frame then
//! lays out and redraws only the dirty part of the tree.

mod bind;
pub(crate) mod element;
mod focus;
pub(crate) mod layout;
mod meaning;
pub(crate) mod node;
pub(crate) mod style;

use std::cell::RefCell;
use std::rc::Rc;

use slotmap::{SlotMap, SparseSecondaryMap, new_key_type};

use self::element::Element;
use self::focus::Focus;
use self::style::{Align, Layout, Style};
use crate::geometry::{Point, Rect};
use crate::graphics::region::Region;
use crate::reactive::on_cleanup;

pub(crate) use self::bind::{bind, bind_element};
pub(crate) use self::focus::{apply_focus_request, focus};
pub(crate) use self::meaning::{
    Kind, describe, describe_kind, describe_selected, describe_tooltip,
};
pub(crate) use self::node::{Node, Typing};

new_key_type! {
    /// Identifies a node in the tree.
    pub struct NodeId;
}

/// What a property change invalidates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Invalidate {
    /// Only where on screen it appears, and how strongly.
    Placement,
    /// Only how much of its children appears.
    Clip,
    Paint,
    Layout,
}

/// A child of the root that covers the window.
pub(crate) struct OpenLayer {
    pub node: NodeId,
    /// Runs when it is to close, if it can be.
    pub dismiss: Option<Rc<dyn Fn()>>,
    /// Receives keys while nothing has the focus.
    pub keys: NodeId,
}

/// Something that shows beside a view, above everything else.
#[derive(Clone, Copy)]
pub(crate) struct Popup {
    pub content: NodeId,
    pub beside: NodeId,
    /// The width that the content takes by itself, once it was measured.
    pub width: Option<f32>,
}

impl Popup {
    pub fn new(content: NodeId, beside: NodeId) -> Self {
        Self {
            content,
            beside,
            width: None,
        }
    }
}

#[derive(Default)]
pub(crate) struct Tree {
    pub nodes: SlotMap<NodeId, Node>,
    pub root: Option<NodeId>,
    pub needs_layout: bool,
    /// The topmost last.
    pub layers: Vec<OpenLayer>,
    pub popups: Vec<Popup>,
    /// Told when the mouse comes to a node and when it leaves.
    pub on_hover: SparseSecondaryMap<NodeId, Rc<dyn Fn(bool)>>,
    /// Screen area left by nodes that are gone.
    pub damage: Region,
    pub animating: Vec<NodeId>,
    pub frame_requested: bool,
    pub focus: Focus,
    /// Scroll containers whose offset or size changed since handlers ran.
    pub scrolled: Vec<NodeId>,
    /// Working memory of the layout.
    pub flow: Vec<NodeId>,
}

thread_local! {
    static TREE: RefCell<Tree> = RefCell::new(Tree::default());
}

/// Runs `f` with exclusive access to the tree.
///
/// Must not be called re-entrantly; callers release the tree before running
/// user code such as event handlers.
pub(crate) fn with_tree<R>(f: impl FnOnce(&mut Tree) -> R) -> R {
    TREE.with(|t| {
        let mut tree = t
            .try_borrow_mut()
            .expect("the UI tree is already borrowed: a handler ran during layout or paint");
        f(&mut tree)
    })
}

/// Marks every node for layout and drawing.
pub(crate) fn invalidate_all() {
    with_tree(|t| {
        for node in t.nodes.values_mut() {
            node.layout_dirty = true;
            node.cache = None;
            node.paint_dirty = true;
            node.child_dirty = true;
        }
        t.needs_layout = true;
        t.frame_requested = true;
    });
}

impl Tree {
    /// Creates a detached node owned by the current reactive scope.
    pub fn create(element: Box<dyn Element>, style: Style) -> NodeId {
        let id = with_tree(|t| t.nodes.insert(Node::new(element, style)));
        on_cleanup(move || with_tree(|t| t.remove(id)));
        id
    }

    /// Creates a node for what `element` draws.
    pub fn leaf(element: impl Element) -> NodeId {
        Self::create(Box::new(element), Style::default())
    }

    /// Moves `child` to the end of `parent`'s children.
    pub fn append(&mut self, parent: NodeId, child: NodeId) {
        self.detach(child);
        if let Some(c) = self.nodes.get_mut(child) {
            c.parent = Some(parent);
        }
        if let Some(p) = self.nodes.get_mut(parent) {
            p.children.push(child);
        }
        self.mark_layout(parent);
        self.mark_paint(child);
    }

    fn detach(&mut self, id: NodeId) {
        self.erase(id);
        let Some(parent) = self.nodes.get_mut(id).and_then(|n| n.parent.take()) else {
            return;
        };
        if let Some(p) = self.nodes.get_mut(parent) {
            p.children.retain(|&c| c != id);
        }
        self.mark_layout(parent);
    }

    /// Forgets how a node and its descendants look and leaves the area they
    /// covered to be repainted.
    pub fn erase(&mut self, id: NodeId) {
        // Nothing inside a node shows without the node.
        let Some(painted) = self.nodes.get_mut(id).and_then(|n| n.painted.take()) else {
            return;
        };
        self.damage.add(painted.visible);
        let children = std::mem::take(&mut self.nodes[id].children);
        children.iter().for_each(|&child| self.erase(child));
        self.nodes[id].children = children;
    }

    /// Removes a node and its descendants.
    pub fn remove(&mut self, id: NodeId) {
        if !self.nodes.contains_key(id) {
            return;
        }
        self.detach(id);
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            self.on_hover.remove(n);
            if let Some(node) = self.nodes.remove(n) {
                stack.extend(node.children);
            }
        }
        self.layers
            .retain(|layer| self.nodes.contains_key(layer.node));
        self.popups
            .retain(|popup| self.nodes.contains_key(popup.content));
        if self.root == Some(id) {
            self.root = None;
        }
        if self.focus.node.is_some_and(|n| !self.nodes.contains_key(n)) {
            self.focus.node = None;
        }
    }

    /// Puts `layer` above everything else. Returns the node that had the focus,
    /// and whether it showed that.
    pub fn open_layer(&mut self, layer: OpenLayer) -> Option<(NodeId, bool)> {
        self.append(self.root?, layer.node);
        self.layers.push(layer);
        self.take_focus()
    }

    /// The part of the tree that can be used now: the topmost layer, or
    /// everything.
    pub fn front(&self) -> Option<NodeId> {
        self.layers.last().map(|layer| layer.node).or(self.root)
    }

    /// Marks `id` for re-measurement, and every ancestor whose size may depend on it.
    pub fn mark_layout(&mut self, id: NodeId) {
        let mut next = Some(id);
        while let Some(n) = next {
            let Some(node) = self.nodes.get_mut(n) else {
                break;
            };
            // A dirty ancestor already has its own ancestors marked. Contents
            // nodes are never measured, so their flag says nothing.
            if node.layout_dirty && n != id && node.style.layout != Layout::Contents {
                break;
            }
            node.layout_dirty = true;
            node.cache = None;
            next = node.parent;
        }
        self.needs_layout = true;
        self.frame_requested = true;
    }

    /// Marks `id` to be drawn again, and its ancestors to be searched for it.
    pub fn mark_paint(&mut self, id: NodeId) {
        if let Some(node) = self.nodes.get_mut(id) {
            node.paint_dirty = true;
            self.mark_ancestors(id);
        }
    }

    /// Marks `id` to be shown elsewhere or at another strength.
    pub fn mark_placement(&mut self, id: NodeId) {
        if let Some(node) = self.nodes.get_mut(id) {
            node.child_dirty = true;
            self.mark_ancestors(id);
        }
    }

    fn mark_ancestors(&mut self, id: NodeId) {
        let mut next = self.nodes.get(id).and_then(|n| n.parent);
        // All of them: a marked node out of view waits, but its own ancestors
        // must look again whether it still is.
        while let Some(ancestor) = next.and_then(|p| self.nodes.get_mut(p)) {
            ancestor.child_dirty = true;
            next = ancestor.parent;
        }
        self.frame_requested = true;
    }

    /// Applies a property value and records what it invalidated.
    pub fn apply(&mut self, id: NodeId, kind: Invalidate, f: impl FnOnce(&mut Node) -> bool) {
        let Some(node) = self.nodes.get_mut(id) else {
            return;
        };
        if !f(node) {
            return;
        }
        let animating = node.element.is_animating();
        match kind {
            Invalidate::Placement => {
                self.mark_placement(id);
                self.mark_bounds(self.nodes[id].parent);
            }
            Invalidate::Clip => {
                self.mark_placement(id);
                self.mark_bounds(Some(id));
            }
            Invalidate::Paint => self.mark_paint(id),
            Invalidate::Layout => {
                self.mark_paint(id);
                self.mark_layout(id);
            }
        }
        if animating && !self.animating.contains(&id) {
            self.animating.push(id);
        }
    }

    /// The node and everything around it, from the inside out.
    pub fn around(&self, id: NodeId) -> impl Iterator<Item = (NodeId, &Node)> {
        let node = |id| Some((id, self.nodes.get(id)?));
        std::iter::successors(node(id), move |(_, inner)| node(inner.parent?))
    }

    /// The node's top left corner in the window.
    pub fn screen_origin(&self, id: NodeId) -> Option<Point> {
        let node = self.nodes.get(id)?;
        let origin = node.rect.origin + node.style.translate;
        let parents = self.around(id).skip(1);
        Some(parents.fold(origin, |at, (_, p)| at + p.style.translate - p.scroll))
    }

    /// The area of `id` in the window, or if it takes up no space, of the view
    /// it is written in.
    pub fn area_of(&self, id: NodeId) -> Option<Rect> {
        let mut around = self.around(id);
        let (id, node) = around.find(|(_, n)| n.style.layout != Layout::Contents)?;
        Some(Rect::from_origin_size(self.screen_origin(id)?, node.size))
    }

    /// The area the node and its descendants cover, before its own translation.
    fn covered_area(&self, id: NodeId) -> Rect {
        let node = &self.nodes[id];
        // What the node itself draws, its shadow included.
        let own = node.rect.outset(node.outset());
        if node.style.clip || node.style.scroll {
            return own;
        }
        node.children.iter().fold(own, |area, &child| {
            let child = &self.nodes[child];
            area.union(&child.bounds.translate(child.style.translate))
        })
    }

    /// Marks the bounds of `from` and of its ancestors as out of date.
    fn mark_bounds(&mut self, from: Option<NodeId>) {
        let mut next = from;
        while let Some(node) = next.and_then(|id| self.nodes.get_mut(id)) {
            // The ancestors of a marked node are marked already.
            if !assign(&mut node.bounds_dirty, true) {
                break;
            }
            next = node.parent;
        }
    }

    /// Brings the bounds of every node up to date.
    pub fn update_bounds(&mut self) {
        if let Some(root) = self.root {
            self.update_bounds_in(root);
        }
    }

    fn update_bounds_in(&mut self, id: NodeId) {
        let node = &mut self.nodes[id];
        if !assign(&mut node.bounds_dirty, false) {
            return;
        }
        let children = std::mem::take(&mut node.children);
        for &child in &children {
            self.update_bounds_in(child);
        }
        self.nodes[id].children = children;
        self.nodes[id].bounds = self.covered_area(id);
    }

    /// Scrolls `id` so that its content starts at `along`; returns whether that
    /// moved it.
    pub fn scroll_to(&mut self, id: NodeId, along: f32) -> bool {
        let Some(node) = self.nodes.get_mut(id) else {
            return false;
        };
        let scroll = node.limit_scroll(along);
        let moved = assign(&mut node.scroll, scroll);
        // Even if it did not move: `along` may be out of range.
        self.report_scroll(id);
        if moved {
            self.mark_placement(id);
        }
        moved
    }

    /// Has the scroll handler of `id` run before the next frame.
    pub fn report_scroll(&mut self, id: NodeId) {
        if self.nodes[id].on_scroll.is_some() && !self.scrolled.contains(&id) {
            self.scrolled.push(id);
            self.frame_requested = true;
        }
    }

    /// Steps running animations; returns whether any is still running.
    pub fn animate(&mut self, dt: f32) -> bool {
        let ids = std::mem::take(&mut self.animating);
        for id in ids {
            let Some(node) = self.nodes.get_mut(id) else {
                continue;
            };
            let running = node.element.animate(dt);
            self.mark_paint(id);
            if running {
                self.animating.push(id);
            }
        }
        !self.animating.is_empty()
    }

    /// The node's children with `Contents` nodes replaced by their own children:
    /// those with a place of their own if `placed`, else those in the flow.
    pub fn flow_children(&self, id: NodeId, placed: bool, out: &mut Vec<NodeId>) {
        let Some(node) = self.nodes.get(id) else {
            return;
        };
        for &child in &node.children {
            match self.nodes.get(child) {
                Some(c) if c.style.layout == Layout::Contents => {
                    self.flow_children(child, placed, out);
                }
                Some(c) if c.style.offset.is_some() != placed => {}
                // Popups are placed once everything else is.
                Some(_) if placed && self.popups.iter().any(|p| p.content == child) => {}
                Some(_) => out.push(child),
                _ => {}
            }
        }
    }
}

/// Makes what `build` returns the content of the window. Layers it opens lie
/// above it.
pub(crate) fn show(build: impl FnOnce() -> NodeId) {
    let window = Tree::create(
        Box::new(element::Empty),
        Style {
            layout: Layout::Stack,
            align: Align::Stretch,
            ..Style::default()
        },
    );
    with_tree(|t| t.root = Some(window));
    let content = build();
    with_tree(|t| {
        t.append(window, content);
        t.nodes[window].children.rotate_right(1);
    });
}

/// Tells the handlers of scroll containers that moved or changed size.
pub(crate) fn report_scrolling() {
    for id in with_tree(|t| std::mem::take(&mut t.scrolled)) {
        let report = with_tree(|t| {
            let node = t.nodes.get(id)?;
            let handler = node.on_scroll.clone()?;
            Some((handler, node.scrolled(), node.scroll_length(node.size)))
        });
        if let Some((handler, offset, view)) = report {
            handler(offset, view);
        }
    }
}

/// Writes `value` into `slot`; returns whether it changed.
pub(crate) fn assign<T: PartialEq>(slot: &mut T, value: T) -> bool {
    if *slot == value {
        return false;
    }
    *slot = value;
    true
}
