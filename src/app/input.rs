//! Pointer input: hit testing, press state, clicks and scrolling.
//!
//! A press goes to the topmost interactive node under the pointer. If the
//! pointer then travels further than the touch slop along the axis of an
//! enclosing scroll container, the press is cancelled and the container
//! scrolls instead; releasing it flings.

use std::time::Instant;

use crate::geometry::{Point, Rect, Size};
use crate::tree::style::Layout;
use crate::tree::{Invalidate, NodeId, Tree, assign, with_tree};

/// Distance a pointer may travel before a press becomes a scroll.
const TOUCH_SLOP: f32 = 8.0;
/// Fling deceleration rate, per second.
const FLING_FRICTION: f32 = 4.0;
/// Speed below which a fling stops, in pixels per second.
const FLING_MIN_SPEED: f32 = 20.0;
/// Pixels scrolled per wheel line.
pub(crate) const WHEEL_LINE: f32 = 48.0;

/// The stage of a pointer interaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerPhase {
    Down,
    Move,
    Up,
    /// The interaction was taken over, e.g. by scrolling.
    Cancel,
}

/// A pointer event delivered to a node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerEvent {
    pub phase: PointerPhase,
    /// Position relative to the node's top-left corner.
    pub position: Point,
    /// The node's size.
    pub size: Size,
}

#[derive(Default)]
pub(crate) struct Input {
    hovered: Option<NodeId>,
    captured: Option<NodeId>,
    scroller: Option<NodeId>,
    scrolling: bool,
    down_at: Point,
    last: Point,
    last_time: Option<Instant>,
    velocity: Point,
    flings: Vec<(NodeId, Point)>,
}

/// The node's top-left corner on screen.
fn screen_origin(tree: &Tree, id: NodeId) -> Option<Point> {
    let node = tree.nodes.get(id)?;
    let mut origin = node.rect.origin + node.style.translate;
    let mut next = node.parent;
    while let Some(p) = next {
        let parent = tree.nodes.get(p)?;
        origin = origin + parent.style.translate - parent.scroll;
        next = parent.parent;
    }
    Some(origin)
}

/// The topmost interactive or scrolling node under `pos`, given how far the
/// parent has moved its content.
fn hit(tree: &Tree, id: NodeId, pos: Point, offset: Point) -> Option<NodeId> {
    let node = tree.nodes.get(id)?;
    let offset = offset + node.style.translate;
    if !node.bounds.translate(offset).contains(pos) {
        return None;
    }
    let rect = node.rect.translate(offset);
    let inside = offset - node.scroll;
    if let Some(found) = node
        .children
        .iter()
        .rev()
        .find_map(|&c| hit(tree, c, pos, inside))
    {
        return Some(found);
    }
    let reacts = node.is_interactive() || node.style.scroll;
    (reacts && rect.contains(pos)).then_some(id)
}

fn nearest_scroller(tree: &Tree, from: NodeId) -> Option<NodeId> {
    let mut next = Some(from);
    while let Some(id) = next {
        let node = tree.nodes.get(id)?;
        if node.style.scroll {
            return Some(id);
        }
        next = node.parent;
    }
    None
}

fn is_horizontal(tree: &Tree, scroller: NodeId) -> bool {
    tree.nodes
        .get(scroller)
        .is_some_and(|n| n.style.layout == Layout::Row)
}

/// Scrolls `id` by `delta` along its axis; returns whether it moved.
fn scroll_by(tree: &mut Tree, id: NodeId, delta: Point) -> bool {
    let Some(node) = tree.nodes.get(id) else {
        return false;
    };
    let along = node.along_scroll(node.scroll + delta);
    tree.scroll_to(id, along)
}

impl Input {
    fn dispatch(&self, id: NodeId, phase: PointerPhase, pos: Point) {
        let target = with_tree(|t| {
            let handler = t.nodes.get(id)?.on_pointer.clone()?;
            let origin = screen_origin(t, id)?;
            Some((handler, origin, t.nodes[id].size))
        });
        if let Some((handler, origin, size)) = target {
            handler(PointerEvent {
                phase,
                position: pos - origin,
                size,
            });
        }
    }

    fn set_pressed(&self, id: NodeId, pressed: bool) {
        with_tree(|t| t.apply(id, Invalidate::Paint, |n| assign(&mut n.pressed, pressed)));
    }

    /// Tracks the interactive node under a mouse that is not pressed; `None`
    /// when the mouse left the window.
    pub fn hover(&mut self, pos: Option<Point>) {
        let target = pos.and_then(|pos| {
            with_tree(|t| {
                let id = t.root.and_then(|r| hit(t, r, pos, Point::ZERO))?;
                t.nodes[id].is_interactive().then_some(id)
            })
        });
        if target == self.hovered {
            return;
        }
        with_tree(|t| {
            for (id, on) in [(self.hovered, false), (target, true)] {
                if let Some(id) = id {
                    t.apply(id, Invalidate::Paint, |n| assign(&mut n.hovered, on));
                }
            }
        });
        self.hovered = target;
    }

    pub fn pointer_down(&mut self, pos: Point) {
        let (target, scroller) = with_tree(|t| {
            let target = t.root.and_then(|r| hit(t, r, pos, Point::ZERO));
            let scroller = target.and_then(|id| nearest_scroller(t, id));
            let interactive = target.filter(|&id| t.nodes[id].is_interactive());
            (interactive, scroller)
        });
        self.captured = target;
        self.scroller = scroller;
        self.scrolling = false;
        self.down_at = pos;
        self.last = pos;
        self.last_time = Some(Instant::now());
        self.velocity = Point::ZERO;
        if let Some(s) = scroller {
            self.flings.retain(|&(id, _)| id != s);
        }
        if let Some(id) = target {
            self.set_pressed(id, true);
            self.dispatch(id, PointerPhase::Down, pos);
        }
    }

    pub fn pointer_move(&mut self, pos: Point) {
        let Some(last_time) = self.last_time else {
            return;
        };
        let now = Instant::now();
        let dt = now.duration_since(last_time).as_secs_f32().max(1e-3);
        let delta = self.last - pos;
        self.velocity = Point::new(
            0.8 * delta.x / dt + 0.2 * self.velocity.x,
            0.8 * delta.y / dt + 0.2 * self.velocity.y,
        );
        self.last = pos;
        self.last_time = Some(now);

        if let Some(scroller) = self.scroller
            && !self.scrolling
        {
            let horizontal = with_tree(|t| is_horizontal(t, scroller));
            let travel = pos - self.down_at;
            let (along, across) = if horizontal {
                (travel.x.abs(), travel.y.abs())
            } else {
                (travel.y.abs(), travel.x.abs())
            };
            if along > TOUCH_SLOP && along > across {
                self.scrolling = true;
                self.cancel_press(pos);
            }
        }

        if self.scrolling {
            if let Some(s) = self.scroller {
                with_tree(|t| scroll_by(t, s, delta));
            }
        } else if let Some(id) = self.captured {
            self.dispatch(id, PointerPhase::Move, pos);
        }
    }

    fn cancel_press(&mut self, pos: Point) {
        if let Some(id) = self.captured.take() {
            self.set_pressed(id, false);
            self.dispatch(id, PointerPhase::Cancel, pos);
        }
    }

    /// Ends the interaction without a click or a fling.
    pub fn pointer_cancel(&mut self, pos: Point) {
        self.cancel_press(pos);
        self.last_time = None;
        self.scroller = None;
        self.scrolling = false;
    }

    pub fn pointer_up(&mut self, pos: Point) {
        let released_after_pause = self
            .last_time
            .is_some_and(|t| t.elapsed().as_secs_f32() > 0.05);
        self.last_time = None;
        if self.scrolling {
            if let Some(s) = self.scroller
                && !released_after_pause
            {
                self.flings.push((s, self.velocity));
                with_tree(|t| t.frame_requested = true);
            }
        } else if let Some(id) = self.captured {
            self.set_pressed(id, false);
            self.dispatch(id, PointerPhase::Up, pos);
            let click = with_tree(|t| {
                let node = t.nodes.get(id)?;
                let handler = node.on_click.clone()?;
                let origin = screen_origin(t, id)?;
                let inside = Rect::from_origin_size(origin, node.size).contains(pos);
                inside.then_some(handler)
            });
            if let Some(on_click) = click {
                on_click();
            }
        }
        self.captured = None;
        self.scroller = None;
        self.scrolling = false;
    }

    /// Scrolls whatever is under `pos`; `by` is how far its content moves.
    pub fn wheel(&mut self, pos: Point, by: Point) {
        with_tree(|t| {
            let Some(target) = t.root.and_then(|r| hit(t, r, pos, Point::ZERO)) else {
                return;
            };
            if let Some(s) = nearest_scroller(t, target) {
                // A plain wheel also moves what only scrolls sideways.
                let x = if by.x == 0.0 { by.y } else { by.x };
                scroll_by(t, s, Point::ZERO - Point::new(x, by.y));
            }
        });
    }

    /// Advances flings by `dt` seconds; returns whether any is still moving.
    pub fn step_flings(&mut self, dt: f32) -> bool {
        let decay = (-FLING_FRICTION * dt).exp();
        self.flings = with_tree(|t| {
            std::mem::take(&mut self.flings)
                .into_iter()
                .filter_map(|(id, v)| {
                    let moved = scroll_by(t, id, Point::new(v.x * dt, v.y * dt));
                    let v = Point::new(v.x * decay, v.y * decay);
                    let speed = v.x.hypot(v.y);
                    (moved && speed > FLING_MIN_SPEED).then_some((id, v))
                })
                .collect()
        });
        !self.flings.is_empty()
    }
}
