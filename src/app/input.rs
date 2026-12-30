//! Pointer input: hit testing, press state, clicks and scrolling.
//!
//! A press goes to the topmost interactive node under the pointer. If the
//! pointer then travels further than the touch slop along the axis of an
//! enclosing scroll container, the press is cancelled and the container
//! scrolls instead; releasing it flings.

use std::collections::VecDeque;
use std::time::Duration;

use web_time::Instant;

use crate::geometry::{Point, Rect, Size};
use crate::tree::style::Layout;
use crate::tree::{Invalidate, Node, NodeId, Tree, assign, focus, with_tree};

/// Distance a pointer may travel before a press becomes a scroll.
const TOUCH_SLOP: f32 = 8.0;
/// Fling deceleration rate, per second.
const FLING_FRICTION: f32 = 2.0;
/// Speed below which a fling stops, in pixels per second.
const FLING_MIN_SPEED: f32 = 20.0;
/// How far back the speed of a pointer is measured. Moves can arrive several
/// at once, so the time between two of them says little.
const SPEED_WINDOW: Duration = Duration::from_millis(100);
/// A pointer that rests this long before it is released does not fling.
const REST: Duration = Duration::from_millis(50);
/// The least time a speed is measured over, about one frame.
const SHORTEST: f32 = 0.008;
/// Pixels scrolled per wheel line.
pub(crate) const WHEEL_LINE: f32 = 48.0;

/// The stage of a pointer interaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerPhase {
    /// A button or a finger went down.
    Down,
    /// It moved while down.
    Move,
    /// It was released.
    Up,
    /// The interaction was taken over, e.g. by scrolling.
    Cancel,
}

/// A pointer event delivered to a node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerEvent {
    /// What happened.
    pub phase: PointerPhase,
    /// Position relative to the node's top-left corner.
    pub position: Point,
    /// The node's size.
    pub size: Size,
}

#[derive(Default)]
pub(crate) struct Input {
    hovered: Option<NodeId>,
    /// The node that was last told that the mouse is over it.
    told: Option<NodeId>,
    captured: Option<NodeId>,
    scroller: Option<NodeId>,
    scrolling: bool,
    down_at: Point,
    /// Where the pressed pointer was lately, oldest first.
    trail: VecDeque<(Instant, Point)>,
    flings: Vec<(NodeId, Point)>,
}

/// The topmost interactive or scrolling node under `pos`.
fn target(tree: &mut Tree, pos: Point) -> Option<NodeId> {
    tree.update_bounds();
    let reacts = |_, node: &Node| node.is_interactive() || node.style.scroll;
    hit(tree, tree.root?, pos, Point::ZERO, &reacts)
}

/// The node under `pos` that is told about the mouse.
fn hover_target(tree: &mut Tree, pos: Point) -> Option<NodeId> {
    if tree.on_hover.is_empty() {
        return None;
    }
    tree.update_bounds();
    let told = |id, node: &Node| node.is_interactive() || tree.on_hover.contains_key(id);
    let mut next = hit(tree, tree.root?, pos, Point::ZERO, &told);
    while let Some(id) = next.filter(|&id| !tree.on_hover.contains_key(id)) {
        next = tree.nodes[id].parent;
    }
    next
}

/// The topmost node under `pos` within `id` that is disabled or `wanted`. The
/// parent of `id` has moved its content by `offset`.
fn hit(
    tree: &Tree,
    id: NodeId,
    pos: Point,
    offset: Point,
    wanted: &impl Fn(NodeId, &Node) -> bool,
) -> Option<NodeId> {
    let node = tree.nodes.get(id)?;
    let offset = offset + node.style.translate;
    if !node.bounds.translate(offset).contains(pos) {
        return None;
    }
    let rect = node.rect.translate(offset);
    if !node.style.enabled {
        return Some(id);
    }
    let inside = offset - node.scroll;
    if let Some(found) = node
        .children
        .iter()
        .rev()
        .find_map(|&c| hit(tree, c, pos, inside, wanted))
    {
        return Some(found);
    }
    (rect.contains(pos) && wanted(id, node)).then_some(id)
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

/// Scrolls by `delta` what is around `from` and scrolls that way: the nearest
/// that is not at its end. Returns it, or the nearest if all are.
fn scroll_nearest(tree: &mut Tree, from: NodeId, horizontal: bool, delta: Point) -> Option<NodeId> {
    let mut nearest = None;
    let mut next = nearest_scroller(tree, from);
    while let Some(id) = next {
        if is_horizontal(tree, id) == horizontal {
            if scroll_by(tree, id, delta) {
                return Some(id);
            }
            nearest = nearest.or(Some(id));
        }
        let parent = tree.nodes[id].parent;
        next = parent.and_then(|parent| nearest_scroller(tree, parent));
    }
    nearest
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
            let origin = t.screen_origin(id)?;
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
        let told = pos.and_then(|pos| with_tree(|t| hover_target(t, pos)));
        if told != self.told {
            self.tell_hover(false);
            self.told = told;
            self.tell_hover(true);
        }
        let target = pos.and_then(|pos| {
            with_tree(|t| {
                let id = target(t, pos)?;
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

    fn tell_hover(&self, inside: bool) {
        let handler = self
            .told
            .and_then(|id| with_tree(|t| t.on_hover.get(id).cloned()));
        if let Some(handler) = handler {
            handler(inside);
        }
    }

    pub fn pointer_down(&mut self, pos: Point) {
        self.tell_hover(false);
        let (target, scroller, typed) = with_tree(|t| {
            let target = target(t, pos);
            let scroller = target.and_then(|id| nearest_scroller(t, id));
            let interactive = target.filter(|&id| t.nodes[id].is_interactive());
            let typed = interactive.filter(|&id| t.nodes[id].typing.is_some());
            // Dragging over a text that scrolls selects.
            let scroller = scroller.filter(|_| typed.is_none() || scroller != typed);
            (interactive, scroller, typed)
        });
        focus(typed, false);
        self.captured = target;
        self.scroller = scroller;
        self.scrolling = false;
        self.down_at = pos;
        self.trail.clear();
        self.trail.push_back((Instant::now(), pos));
        self.flings.clear();
        if let Some(id) = target {
            self.set_pressed(id, true);
            self.dispatch(id, PointerPhase::Down, pos);
        }
    }

    pub fn pointer_move(&mut self, pos: Point) {
        let Some(&(_, last)) = self.trail.back() else {
            return;
        };
        let now = Instant::now();
        let delta = last - pos;
        self.trail
            .retain(|(time, _)| now.duration_since(*time) <= SPEED_WINDOW);
        self.trail.push_back((now, pos));

        let travel = pos - self.down_at;
        let (across, down) = (travel.x.abs(), travel.y.abs());
        if let Some(from) = self.scroller
            && !self.scrolling
            && across.max(down) > TOUCH_SLOP
            && let Some(scroller) = with_tree(|t| scroll_nearest(t, from, across > down, delta))
        {
            self.scroller = Some(scroller);
            self.scrolling = true;
            self.cancel_press(pos);
        } else if self.scrolling {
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
        self.trail.clear();
        self.scroller = None;
        self.scrolling = false;
    }

    pub fn pointer_up(&mut self, pos: Point) {
        let velocity = self.velocity();
        self.trail.clear();
        if self.scrolling {
            if let Some(s) = self.scroller
                && let Some(velocity) = velocity
            {
                self.flings.push((s, velocity));
                with_tree(|t| t.frame_requested = true);
            }
        } else if let Some(id) = self.captured {
            self.set_pressed(id, false);
            self.dispatch(id, PointerPhase::Up, pos);
            let click = with_tree(|t| {
                let node = t.nodes.get(id)?;
                let handler = node.on_click.clone()?;
                let origin = t.screen_origin(id)?;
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

    /// How fast content follows the pointer, unless that rests.
    fn velocity(&self) -> Option<Point> {
        let (&(start, from), &(end, to)) = (self.trail.front()?, self.trail.back()?);
        let time = end.duration_since(start).as_secs_f32().max(SHORTEST);
        (end.elapsed() <= REST).then(|| (from - to) * (1.0 / time))
    }

    /// Scrolls whatever is under `pos`; `by` is how far its content moves.
    pub fn wheel(&mut self, pos: Point, by: Point) {
        self.tell_hover(false);
        with_tree(|t| {
            let Some(target) = target(t, pos) else {
                return;
            };
            let sideways = by.x.abs() > by.y.abs();
            let found = scroll_nearest(t, target, sideways, Point::ZERO - by);
            // A plain wheel also moves what only scrolls sideways.
            if found.is_none()
                && !sideways
                && let Some(s) = nearest_scroller(t, target)
            {
                let x = if t.nodes[s].mirrored { by.y } else { -by.y };
                scroll_by(t, s, Point::new(x, 0.0));
            }
        });
    }

    /// Advances flings by `dt` seconds; returns whether any is still moving.
    pub fn step_flings(&mut self, dt: f32) -> bool {
        // The first frame after a rest only starts the clock.
        if dt <= 0.0 {
            return !self.flings.is_empty();
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphics::image::Images;
    use crate::graphics::region::Region;
    use crate::graphics::scene::Scene;
    use crate::reactive::signal;
    use crate::theme::Theme;
    use crate::view;
    use crate::views::View;
    use crate::views::{Column, Scroll, Stack};

    const VIEWPORT: Size = Size::new(200.0, 200.0);

    fn frame(scene: &mut Scene) -> Region {
        with_tree(|t| {
            let theme = Theme::default();
            crate::tree::layout::layout(t, VIEWPORT, &theme);
            scene.update(t, &theme, crate::Color::WHITE)
        })
    }

    fn scene() -> Scene {
        let mut scene = Scene::new(Images::new(1024), false);
        scene.resize(VIEWPORT, 1.0);
        frame(&mut scene);
        scene
    }

    /// Whether `region` is one rectangle around `y0..y1` of the button column,
    /// give or take the smooth edges.
    fn covers(region: &Region, y0: f32, y1: f32) -> bool {
        matches!(region.rects(), [r] if (r.y() - y0).abs() <= 1.0 && (r.bottom() - y1).abs() <= 1.0)
    }

    #[test]
    fn a_click_repaints_only_what_it_changed() {
        let count = signal(0);
        let color = move || {
            if count.get() % 2 == 0 {
                crate::Color::BLACK
            } else {
                crate::Color::WHITE
            }
        };
        let root = view! {
            Column(padding: 10, gap: 10) {
                Stack(size: 50, on_click: move || count.update(|c| *c += 1))
                Stack(size: 20, background: color)
            }
        }
        .node();
        with_tree(|t| t.root = Some(root));
        let mut scene = scene();

        let mut input = Input::default();
        input.pointer_down(Point::new(30.0, 30.0));
        // The press highlight covers the button only.
        assert!(covers(&frame(&mut scene), 10.0, 60.0));

        input.pointer_up(Point::new(30.0, 30.0));
        assert_eq!(count.get_untracked(), 1);
        // Released button plus the recoloured indicator below it.
        assert!(covers(&frame(&mut scene), 10.0, 90.0));
        assert!(frame(&mut scene).is_empty(), "nothing changed since");
    }

    #[test]
    fn dragging_past_the_slop_scrolls_and_cancels_the_press() {
        let clicks = signal(0);
        let id = view! {
            Scroll(height: 100) {
                for _row in 0..10 {
                    Stack(size: 40, on_click: move || clicks.update(|c| *c += 1))
                }
            }
        }
        .node();
        with_tree(|t| t.root = Some(id));
        scene();

        let mut input = Input::default();
        input.pointer_down(Point::new(10.0, 90.0));
        input.pointer_move(Point::new(10.0, 60.0));
        input.pointer_up(Point::new(10.0, 60.0));
        assert_eq!(clicks.get_untracked(), 0);
        assert_eq!(with_tree(|t| t.nodes[id].scroll.y), 30.0);
    }

    /// A page with a box that scrolls down and a row that scrolls sideways.
    fn nested() -> [NodeId; 3] {
        let page = view! {
            Scroll(height: 200) {
                Scroll(height: 100) { Stack(width: 200, height: 130) }
                Scroll(layout: Layout::Row, width: 200) { Stack(width: 400, height: 50) }
                Stack(width: 200, height: 400)
            }
        }
        .node();
        with_tree(|t| t.root = Some(page));
        scene();
        with_tree(|t| [page, t.nodes[page].children[0], t.nodes[page].children[1]])
    }

    #[test]
    fn the_wheel_goes_on_outside_what_is_at_its_end() {
        let [page, inner, row] = nested();
        let scroll = |id| with_tree(|t| t.nodes[id].scroll);
        let mut input = Input::default();
        let down = Point::new(0.0, -30.0);
        input.wheel(Point::new(10.0, 10.0), down);
        assert_eq!((scroll(inner).y, scroll(page).y), (30.0, 0.0));
        input.wheel(Point::new(10.0, 10.0), down);
        assert_eq!((scroll(inner).y, scroll(page).y), (30.0, 30.0));
        input.wheel(Point::new(10.0, 90.0), down);
        assert_eq!((scroll(row).x, scroll(page).y), (0.0, 60.0));
        input.wheel(Point::new(10.0, 60.0), Point::new(-30.0, 0.0));
        assert_eq!((scroll(row).x, scroll(page).y), (30.0, 60.0));
    }

    #[test]
    fn a_drag_scrolls_what_scrolls_its_way() {
        let [page, _, row] = nested();
        let scroll = |id| with_tree(|t| t.nodes[id].scroll);
        let mut input = Input::default();
        input.pointer_down(Point::new(10.0, 130.0));
        input.pointer_move(Point::new(12.0, 100.0));
        input.pointer_up(Point::new(12.0, 100.0));
        assert_eq!((scroll(row).x, scroll(page).y), (0.0, 30.0));
    }

    #[test]
    fn a_released_drag_goes_on() {
        let [page, ..] = nested();
        let scroll = || with_tree(|t| t.nodes[page].scroll.y);
        let mut input = Input::default();
        input.pointer_down(Point::new(10.0, 190.0));
        input.pointer_move(Point::new(10.0, 170.0));
        input.pointer_move(Point::new(10.0, 160.0));
        input.pointer_up(Point::new(10.0, 160.0));
        let released_at = scroll();
        assert!(input.step_flings(0.0), "the first frame has no length");
        input.step_flings(0.016);
        assert!(scroll() > released_at);
        input.pointer_down(Point::new(10.0, 190.0));
        assert!(!input.step_flings(0.016), "a touch stops it");
    }

    #[test]
    fn moves_that_arrive_together_do_not_add_speed() {
        let mut input = Input::default();
        let start = Instant::now();
        let end = start + Duration::from_millis(20);
        let trail = [(start, 40.0), (end, 30.0), (end, 20.0)];
        input
            .trail
            .extend(trail.map(|(time, y)| (time, Point::new(0.0, y))));
        let speed = input.velocity().map(|v| v.y);
        assert_eq!(speed.map(f32::round), Some(1000.0));
    }

    #[test]
    fn a_cancelled_touch_is_not_a_click() {
        let clicks = signal(0);
        let root = view! {
            Stack(size: 200) {
                Stack(size: 20, on_click: move || clicks.update(|n| *n += 1))
            }
        }
        .node();
        with_tree(|t| t.root = Some(root));
        scene();
        let mut input = Input::default();
        input.pointer_down(Point::new(5.0, 5.0));
        input.pointer_cancel(Point::new(5.0, 5.0));
        input.pointer_up(Point::new(5.0, 5.0));
        assert_eq!(clicks.get(), 0);
    }

    #[test]
    fn a_view_is_touched_outside_of_its_parents() {
        let clicks = signal(0);
        let at = signal(Point::ZERO);
        let root = view! {
            Stack(size: 200) {
                Stack(size: 40) {
                    Stack(size: 30) {
                        Stack(size: 20, translate: at, on_click: move || clicks.update(|n| *n += 1))
                    }
                }
            }
        }
        .node();
        with_tree(|t| t.root = Some(root));
        scene();
        let mut input = Input::default();
        for (i, x) in [100.0, 60.0, 0.0, 150.0].into_iter().enumerate() {
            at.set(Point::new(x, 0.0));
            input.pointer_down(Point::new(x + 5.0, 5.0));
            input.pointer_up(Point::new(x + 5.0, 5.0));
            assert_eq!(clicks.get_untracked(), i + 1);
        }
    }

    #[test]
    fn a_translated_view_is_touched_where_it_shows() {
        let clicks = signal(0);
        let at = signal(Point::ZERO);
        let root = view! {
            Stack(size: 200) {
                Stack(size: 20, translate: at) {
                    Stack(size: 20, on_click: move || clicks.update(|n| *n += 1))
                }
            }
        }
        .node();
        with_tree(|t| t.root = Some(root));
        scene();
        at.set(Point::new(100.0, 0.0));
        let mut input = Input::default();
        for x in [10.0, 110.0] {
            input.pointer_down(Point::new(x, 10.0));
            input.pointer_up(Point::new(x, 10.0));
        }
        assert_eq!(clicks.get(), 1);
    }
}
