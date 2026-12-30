//! Box layout: rows, columns and stacks with weights, gaps and alignment.
//!
//! Layout runs in two passes, as in Compose. `measure` hands each node
//! [`Constraints`] and receives its size, positioning the children relative
//! to the node on the way. `place` turns those relative offsets into absolute
//! rectangles. A node whose constraints and subtree are unchanged returns its
//! cached size, and `place` skips subtrees that neither moved nor changed, so
//! a frame costs work proportional to what changed.

use std::ops::Range;

use crate::geometry::{Constraints, Point, Rect, Size};
use crate::theme::Theme;
use crate::tree::style::{Align, Justify, Layout, Length, Style};
use crate::tree::{NodeId, Popup, Tree, assign};

/// Space between a view and what opens beside it, and between that and the
/// edges of the window.
const POPUP_GAP: f32 = 4.0;

/// Lays out the tree to fill `viewport`.
pub(crate) fn layout(tree: &mut Tree, viewport: Size, theme: &Theme) {
    let Some(root) = tree.root else {
        return;
    };
    measure(tree, root, Constraints::tight(viewport), theme);
    place(tree, root, Point::ZERO, false);
    tree.needs_layout = false;
}

/// Puts every popup beside its view, which scrolling moves without a layout.
pub(crate) fn place_popups(tree: &mut Tree, viewport: Size, theme: &Theme) {
    for i in 0..tree.popups.len() {
        place_popup(tree, i, viewport, theme);
    }
}

/// Lays out a popup as wide as its content, within the window. It goes below the
/// view it belongs to, or above it where there is more room, and is no higher
/// than that room.
fn place_popup(tree: &mut Tree, index: usize, viewport: Size, theme: &Theme) {
    let Popup {
        content,
        beside,
        width,
    } = tree.popups[index];
    let Some(anchor) = tree.area_of(beside) else {
        return;
    };
    // Measuring it without limits would forget how far it is scrolled.
    let scrolled = tree.nodes[content].scrolled();
    let width = match width {
        Some(width) if !tree.nodes[content].layout_dirty => width,
        _ => {
            let any = Constraints::loose(Size::new(f32::INFINITY, f32::INFINITY));
            let width = measure(tree, content, any, theme).width.ceil();
            tree.popups[index].width = Some(width);
            width
        }
    };
    let width = width.min(viewport.width);
    let below = viewport.height - anchor.bottom() - 2.0 * POPUP_GAP;
    let above = anchor.y() - 2.0 * POPUP_GAP;
    let room = Constraints {
        min: Size::new(width, 0.0),
        max: Size::new(width, below.max(above).max(0.0)),
    };
    let height = measure(tree, content, room, theme).height;
    let node = &mut tree.nodes[content];
    node.scroll = node.limit_scroll(scrolled);
    let down = height <= below || below >= above;
    let y = match down {
        true => anchor.bottom() + POPUP_GAP,
        false => anchor.y() - POPUP_GAP - height,
    };
    // Lined up with the start of the view, or with its end if only that fits.
    let (left, right) = (anchor.x(), anchor.right() - width);
    let x = match theme.right_to_left {
        true if right < 0.0 => left,
        true => right,
        false if left + width > viewport.width => right,
        false => left,
    };
    let x = x.min(viewport.width - width).max(0.0);
    tree.nodes[content].offset = Point::new(x.round(), y.round());
    tree.mark_bounds(Some(content));
    place(tree, content, Point::ZERO, false);
}

/// The constraints a node applies to itself from its width and height.
fn own_constraints(style: &Style, parent: Constraints) -> Constraints {
    let axis = |length: Length, min: f32, max: f32, style_min: f32, style_max: f32| {
        let (lo, hi) = match length {
            Length::Px(v) => {
                let v = v.clamp(min, max.max(min));
                (v, v)
            }
            Length::Fill if max.is_finite() => (max, max),
            Length::Fill | Length::Auto => (min, max),
        };
        let lo = lo.max(style_min).min(style_max);
        let hi = hi.min(style_max).max(lo);
        (lo, hi)
    };
    let (min_w, max_w) = axis(
        style.width,
        parent.min.width,
        parent.max.width,
        style.min_width,
        style.max_width,
    );
    let (min_h, max_h) = axis(
        style.height,
        parent.min.height,
        parent.max.height,
        style.min_height,
        style.max_height,
    );
    Constraints {
        min: Size::new(min_w, min_h),
        max: Size::new(max_w, max_h),
    }
}

fn measure(tree: &mut Tree, id: NodeId, constraints: Constraints, theme: &Theme) -> Size {
    let node = &tree.nodes[id];
    if !node.layout_dirty
        && let Some((cached, size)) = node.cache
        && cached == constraints
    {
        return size;
    }
    let style = node.style.clone();
    let own = own_constraints(&style, constraints);
    let inner = own.deflate(style.padding);

    // The children in the flow, then those with a place of their own.
    let first = tree.flow.len();
    let placed = push_children(tree, id, false);
    let end = push_children(tree, id, true);

    let size = if first == end {
        let content = tree.nodes[id].element.measure(theme, inner.max);
        // Measuring may change what is drawn, such as where text wraps.
        tree.mark_paint(id);
        own.constrain(pad(content, &style))
    } else {
        match style.layout {
            Layout::Row => flex(tree, id, &style, own, first..placed, Axes(true), theme),
            Layout::Column => flex(tree, id, &style, own, first..placed, Axes(false), theme),
            Layout::Stack | Layout::Contents => stack(tree, &style, own, first..placed, theme),
        }
    };

    let content = Constraints::loose(Size::new(
        size.width - style.padding.horizontal(),
        size.height - style.padding.vertical(),
    ));
    for i in placed..end {
        let child = tree.flow[i];
        measure(tree, child, content, theme);
        let at = tree.nodes[child].style.offset.unwrap_or_default();
        tree.nodes[child].offset = Point::new(style.padding.left + at.x, style.padding.top + at.y);
    }
    if theme.right_to_left {
        for i in first..end {
            let child = &mut tree.nodes[tree.flow[i]];
            child.offset.x = size.width - child.offset.x - child.size.width;
        }
    }
    tree.flow.truncate(first);

    let node = &mut tree.nodes[id];
    let scrolled = node.scrolled();
    node.mirrored = theme.right_to_left;
    let resized = node.size != size;
    node.size = size;
    node.cache = Some((constraints, size));
    node.layout_dirty = false;
    node.needs_place = true;
    if style.scroll {
        let scroll = node.limit_scroll(scrolled);
        if assign(&mut node.scroll, scroll) || resized {
            tree.report_scroll(id);
        }
    }
    size
}

/// Puts children of `id` at the end of the working memory; returns its new end.
fn push_children(tree: &mut Tree, id: NodeId, placed: bool) -> usize {
    let mut flow = std::mem::take(&mut tree.flow);
    tree.flow_children(id, placed, &mut flow);
    tree.flow = flow;
    tree.flow.len()
}

fn pad(content: Size, style: &Style) -> Size {
    Size::new(
        content.width + style.padding.horizontal(),
        content.height + style.padding.vertical(),
    )
}

/// Main- and cross-axis accessors for a row (`horizontal`) or column.
#[derive(Clone, Copy)]
struct Axes(bool);

impl Axes {
    fn main(self, s: Size) -> f32 {
        if self.0 { s.width } else { s.height }
    }

    fn cross(self, s: Size) -> f32 {
        if self.0 { s.height } else { s.width }
    }

    fn size(self, main: f32, cross: f32) -> Size {
        if self.0 {
            Size::new(main, cross)
        } else {
            Size::new(cross, main)
        }
    }

    fn point(self, main: f32, cross: f32) -> Point {
        if self.0 {
            Point::new(main, cross)
        } else {
            Point::new(cross, main)
        }
    }
}

fn child_align(tree: &Tree, child: NodeId, parent: Align) -> Align {
    tree.nodes[child].style.align_self.unwrap_or(parent)
}

/// Weight of a child along the main axis; `Fill` counts as weight 1.
fn child_weight(tree: &Tree, child: NodeId, axes: Axes) -> f32 {
    let style = &tree.nodes[child].style;
    let length = if axes.0 { style.width } else { style.height };
    match (style.weight, length) {
        (w, _) if w > 0.0 => w,
        (_, Length::Fill) => 1.0,
        _ => 0.0,
    }
}

/// Lays out the children in `flow` along one axis.
fn flex(
    tree: &mut Tree,
    id: NodeId,
    style: &Style,
    own: Constraints,
    flow: Range<usize>,
    axes: Axes,
    theme: &Theme,
) -> Size {
    let inner = own.deflate(style.padding);
    let main_max = if style.scroll {
        f32::INFINITY
    } else {
        axes.main(inner.max)
    };
    let cross_max = axes.cross(inner.max);
    let gaps = style.gap * flow.len().saturating_sub(1) as f32;

    let child_constraints = |tree: &Tree, child: NodeId, main_min: f32, main_max: f32| {
        let stretch =
            child_align(tree, child, style.align) == Align::Stretch && cross_max.is_finite();
        Constraints {
            min: axes.size(main_min, if stretch { cross_max } else { 0.0 }),
            max: axes.size(main_max, cross_max),
        }
    };

    // Unweighted children first, each offered what the previous ones left.
    let mut fixed = 0.0;
    let mut total_weight = 0.0;
    for i in flow.clone() {
        let child = tree.flow[i];
        let weight = child_weight(tree, child, axes);
        if weight > 0.0 && main_max.is_finite() {
            total_weight += weight;
            continue;
        }
        let before = style.gap * (i - flow.start) as f32;
        let remaining = (main_max - fixed - before).max(0.0);
        let c = child_constraints(tree, child, 0.0, remaining);
        fixed += axes.main(measure(tree, child, c, theme));
    }

    // Weighted children split the rest in proportion to their weights.
    if total_weight > 0.0 {
        let free = (main_max - fixed - gaps).max(0.0);
        for i in flow.clone() {
            let child = tree.flow[i];
            let weight = child_weight(tree, child, axes);
            if weight <= 0.0 {
                continue;
            }
            let share = (free * weight / total_weight).floor();
            let c = child_constraints(tree, child, share, share);
            measure(tree, child, c, theme);
        }
    }

    let sizes = || tree.flow[flow.clone()].iter().map(|&c| tree.nodes[c].size);
    let content_main = sizes().map(|s| axes.main(s)).sum::<f32>() + gaps;
    let content_cross = sizes().map(|s| axes.cross(s)).fold(0.0, f32::max);
    let size = own.constrain(pad(axes.size(content_main, content_cross), style));

    let corner = Size::new(style.padding.left, style.padding.top);
    let (padding_main, padding_cross) = (axes.main(corner), axes.cross(corner));
    let inner_size = Size::new(
        size.width - style.padding.horizontal(),
        size.height - style.padding.vertical(),
    );
    let free = if style.scroll {
        0.0
    } else {
        (axes.main(inner_size) - content_main).max(0.0)
    };
    let n = flow.len() as f32;
    let (start, between) = match style.justify {
        Justify::Start => (0.0, 0.0),
        Justify::Center => (free / 2.0, 0.0),
        Justify::End => (free, 0.0),
        Justify::SpaceBetween if n > 1.0 => (0.0, free / (n - 1.0)),
        Justify::SpaceBetween => (0.0, 0.0),
        Justify::SpaceAround => (free / n / 2.0, free / n),
        Justify::SpaceEvenly => (free / (n + 1.0), free / (n + 1.0)),
    };

    let mut pos = padding_main + start;
    for i in flow {
        let child = tree.flow[i];
        let s = tree.nodes[child].size;
        let cross_free = (axes.cross(inner_size) - axes.cross(s)).max(0.0);
        let cross = padding_cross
            + match child_align(tree, child, style.align) {
                Align::Start | Align::Stretch => 0.0,
                Align::Center => cross_free / 2.0,
                Align::End => cross_free,
            };
        tree.nodes[child].offset = axes.point(pos.round(), cross.round());
        pos += axes.main(s) + style.gap + between;
    }

    if style.scroll {
        tree.nodes[id].content_size = pad(axes.size(content_main, content_cross), style);
    }
    size
}

/// Lays out the children in `flow` on top of each other.
fn stack(
    tree: &mut Tree,
    style: &Style,
    own: Constraints,
    flow: Range<usize>,
    theme: &Theme,
) -> Size {
    let inner = own.deflate(style.padding);
    let mut content = Size::ZERO;
    for i in flow.clone() {
        let child = tree.flow[i];
        let stretch = child_align(tree, child, style.align) == Align::Stretch;
        let c = if stretch && inner.max.width.is_finite() && inner.max.height.is_finite() {
            Constraints::tight(inner.max)
        } else {
            Constraints::loose(inner.max)
        };
        let size = measure(tree, child, c, theme);
        content.width = content.width.max(size.width);
        content.height = content.height.max(size.height);
    }
    let size = own.constrain(pad(content, style));
    let inner_size = Size::new(
        size.width - style.padding.horizontal(),
        size.height - style.padding.vertical(),
    );
    for i in flow {
        let child = tree.flow[i];
        let s = tree.nodes[child].size;
        let k = match child_align(tree, child, style.align) {
            Align::Start | Align::Stretch => 0.0,
            Align::Center => 0.5,
            Align::End => 1.0,
        };
        tree.nodes[child].offset = Point::new(
            (style.padding.left + (inner_size.width - s.width) * k).round(),
            (style.padding.top + (inner_size.height - s.height) * k).round(),
        );
    }
    size
}

/// Computes absolute rectangles from offsets, redrawing whatever moved.
fn place(tree: &mut Tree, id: NodeId, parent_origin: Point, parent_moved: bool) {
    let node = &tree.nodes[id];
    let contents = node.style.layout == Layout::Contents;
    let rect = if contents {
        Rect::from_origin_size(parent_origin, Size::ZERO)
    } else {
        Rect::from_origin_size(parent_origin + node.offset, node.size)
    };
    let moved = rect != node.rect;
    // Contents nodes are never measured, so `needs_place` says nothing about
    // their children; always descend and let each child decide.
    if !contents && !moved && !parent_moved && !node.needs_place {
        return;
    }
    if moved {
        tree.mark_paint(id);
    }

    let node = &mut tree.nodes[id];
    node.rect = rect;
    node.needs_place = false;
    node.bounds_dirty = true;
    let children = std::mem::take(&mut node.children);
    for &child in &children {
        place(tree, child, rect.origin, moved);
    }
    tree.nodes[id].children = children;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Insets;
    use crate::tree::element::Element;
    use crate::tree::{Tree, with_tree};

    struct Fixed(Size);

    impl Element for Fixed {
        fn measure(&mut self, _: &Theme, _: Size) -> Size {
            self.0
        }
    }

    fn leaf(w: f32, h: f32, style: Style) -> NodeId {
        Tree::create(Box::new(Fixed(Size::new(w, h))), style)
    }

    fn container(layout: Layout, style: Style, children: &[NodeId]) -> NodeId {
        let id = Tree::create(
            Box::new(crate::tree::element::Empty),
            Style { layout, ..style },
        );
        with_tree(|t| children.iter().for_each(|&c| t.append(id, c)));
        id
    }

    fn run(root: NodeId, viewport: Size) {
        with_tree(|t| {
            t.root = Some(root);
            layout(t, viewport, &Theme::default());
        });
    }

    fn rect(id: NodeId) -> Rect {
        with_tree(|t| t.nodes[id].rect)
    }

    #[test]
    fn row_with_gap_padding_and_weight() {
        let a = leaf(50.0, 20.0, Style::default());
        let b = leaf(
            0.0,
            10.0,
            Style {
                weight: 1.0,
                ..Default::default()
            },
        );
        let c = leaf(30.0, 40.0, Style::default());
        let row = container(
            Layout::Row,
            Style {
                gap: 10.0,
                padding: Insets::all(5.0),
                align: Align::Center,
                ..Default::default()
            },
            &[a, b, c],
        );
        run(row, Size::new(300.0, 100.0));
        assert_eq!(rect(row), Rect::new(0.0, 0.0, 300.0, 100.0));
        assert_eq!(rect(a), Rect::new(5.0, 40.0, 50.0, 20.0));
        assert_eq!(rect(b), Rect::new(65.0, 45.0, 190.0, 10.0));
        assert_eq!(rect(c), Rect::new(265.0, 30.0, 30.0, 40.0));
    }

    #[test]
    fn column_justify_space_between_and_auto_size() {
        let a = leaf(10.0, 10.0, Style::default());
        let b = leaf(20.0, 10.0, Style::default());
        let col = container(
            Layout::Column,
            Style {
                height: Length::Px(100.0),
                justify: Justify::SpaceBetween,
                ..Default::default()
            },
            &[a, b],
        );
        let root = container(Layout::Stack, Style::default(), &[col]);
        run(root, Size::new(200.0, 200.0));
        assert_eq!(rect(col), Rect::new(0.0, 0.0, 20.0, 100.0));
        assert_eq!(rect(b), Rect::new(0.0, 90.0, 20.0, 10.0));
    }

    #[test]
    fn stack_centers_and_absolute_children_leave_the_flow() {
        let a = leaf(20.0, 20.0, Style::default());
        let pinned = leaf(
            5.0,
            5.0,
            Style {
                offset: Some(Point::new(1.0, 2.0)),
                ..Default::default()
            },
        );
        let stack = container(
            Layout::Stack,
            Style {
                align: Align::Center,
                padding: Insets::all(10.0),
                ..Default::default()
            },
            &[a, pinned],
        );
        run(stack, Size::new(100.0, 60.0));
        assert_eq!(rect(a), Rect::new(40.0, 20.0, 20.0, 20.0));
        assert_eq!(rect(pinned), Rect::new(11.0, 12.0, 5.0, 5.0));
    }

    #[test]
    fn children_added_to_a_contents_node_are_placed() {
        let first = leaf(10.0, 10.0, Style::default());
        let group = container(Layout::Contents, Style::default(), &[first]);
        let col = container(Layout::Column, Style::default(), &[group]);
        run(col, Size::new(100.0, 100.0));

        let second = leaf(10.0, 20.0, Style::default());
        with_tree(|t| t.append(group, second));
        run(col, Size::new(100.0, 100.0));
        assert_eq!(rect(second), Rect::new(0.0, 10.0, 10.0, 20.0));
    }

    #[test]
    fn clean_subtrees_use_the_cache() {
        let a = leaf(10.0, 10.0, Style::default());
        let b = leaf(10.0, 10.0, Style::default());
        let col = container(Layout::Column, Style::default(), &[a, b]);
        run(col, Size::new(100.0, 100.0));
        with_tree(|t| {
            for node in [a, b, col] {
                t.nodes[node].paint_dirty = false;
            }
            t.nodes[a].element = Box::new(Fixed(Size::new(10.0, 30.0)));
            t.mark_layout(a);
            assert!(!t.nodes[b].layout_dirty);
            layout(t, Size::new(100.0, 100.0), &Theme::default());
            assert_eq!(t.nodes[b].rect, Rect::new(0.0, 30.0, 10.0, 10.0));
            // `a` grew and `b` moved; the column is as it was.
            let dirty = [a, b, col].map(|n| t.nodes[n].paint_dirty);
            assert_eq!(dirty, [true, true, false]);
        });
    }
}
