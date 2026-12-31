//! Scrolling containers.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use super::container;
use crate::geometry::Point;
use crate::reactive::{Scope, Signal, effect, signal};
use crate::tree::style::{Layout, Length, Style};
use crate::tree::{NodeId, with_tree};
use crate::views::{IntoProp, View, node_container, node_widget};

node_widget!(
    /// A column that scrolls when its content is taller than itself. Set
    /// `layout: Layout::Row` to scroll horizontally.
    ///
    /// It scrolls by dragging, with a fling on release, and by the mouse
    /// wheel. Scrolling moves the content without laying it out again.
    Scroll
);

impl Default for Scroll {
    fn default() -> Self {
        Self {
            node: container(Style {
                scroll: true,
                ..Style::default()
            }),
        }
    }
}

node_container!(Scroll);

impl Scroll {
    /// An empty container that scrolls.
    pub fn new() -> Self {
        Self::default()
    }

    /// How far the content is scrolled, in logical pixels. Writing the signal
    /// scrolls; when the user scrolls, the signal follows. A value beyond the
    /// end, such as `f32::INFINITY`, becomes the end.
    pub fn offset(self, offset: Signal<f32>) -> Self {
        bind_offset(self.node, offset);
        self
    }
}

fn bind_offset(node: NodeId, offset: Signal<f32>) {
    on_scroll(node, move |along, _| offset.set_if_changed(along));
    effect(move || {
        let along = offset.get();
        with_tree(|t| t.scroll_to(node, along));
    });
}

/// Runs `f` with the offset and the visible length whenever either changes.
fn on_scroll(node: NodeId, f: impl Fn(f32, f32) + 'static) {
    with_tree(|t| {
        let slot = &mut t.nodes[node].on_scroll;
        *slot = Some(match slot.take() {
            Some(first) => Rc::new(move |along, view| {
                first(along, view);
                f(along, view);
            }),
            None => Rc::new(f),
        });
    });
}

node_widget!(
    /// A scrolling column of rows of equal height, of which only those in view
    /// exist. Its cost does not depend on the number of rows.
    ///
    /// ```
    /// use ruthless::prelude::*;
    ///
    /// fn contacts(names: Signal<Vec<String>>) -> impl View {
    ///     let row = move |i| {
    ///         let name = move || names.with(|names| names.get(i).cloned().unwrap_or_default());
    ///         view! { Text(name) }
    ///     };
    ///     view! { List(move || names.with(Vec::len), 48.0, row, size: Length::Fill) }
    /// }
    /// ```
    ///
    /// A row is built when it comes into view and freed when it leaves, so
    /// whatever it must remember belongs outside of it.
    List
);

impl List {
    /// A list of `count` rows, each built by `row` when it comes into view.
    pub fn new<V: View>(
        count: impl IntoProp<usize>,
        row_height: f32,
        row: impl Fn(usize) -> V + 'static,
    ) -> Self {
        let node = Scroll::new().node();
        let total = signal(0);
        count.into_prop().forward(total);
        let content = container(Style {
            layout: Layout::Stack,
            width: Length::Fill,
            ..Style::default()
        });
        with_tree(|t| t.append(node, content));
        effect(move || {
            let height = total.get() as f32 * row_height;
            with_tree(|t| {
                t.nodes[content].style.height = Length::Px(height);
                t.mark_layout(content);
            });
        });

        // The rows that show, from the first up to but not including the last.
        let shown = signal((0, 0));
        on_scroll(node, move |along, view| {
            let first = (along / row_height).floor() as usize;
            let last = ((along + view) / row_height).ceil() as usize;
            shown.set_if_changed((first, last));
        });
        let owner = Scope::current();
        let rows: Rc<Cell<HashMap<usize, Scope>>> = Rc::default();
        effect(move || {
            let (first, last) = shown.get();
            let range = first..last.min(total.get());
            let mut built = rows.take();
            built.retain(|i, scope| {
                let keep = range.contains(i);
                if !keep {
                    scope.dispose();
                }
                keep
            });
            for i in range {
                built.entry(i).or_insert_with(|| {
                    let scope = owner.child();
                    scope.run(|| {
                        let place = container(Style {
                            layout: Layout::Stack,
                            offset: Some(Point::new(0.0, i as f32 * row_height)),
                            width: Length::Fill,
                            height: Length::Px(row_height),
                            ..Style::default()
                        });
                        let view = row(i).node();
                        with_tree(|t| {
                            t.append(place, view);
                            t.append(content, place);
                        });
                    });
                    scope
                });
            }
            rows.set(built);
        });
        Self { node }
    }

    /// How far the list is scrolled; see [`Scroll::offset`].
    pub fn offset(self, offset: Signal<f32>) -> Self {
        bind_offset(self.node, offset);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{Rect, Size};
    use crate::reactive::on_cleanup;
    use crate::theme::Theme;
    use crate::tree::report_scrolling;
    use crate::view;
    use crate::views::{Column, Stack};

    fn settle(root: NodeId) {
        with_tree(|t| t.root = Some(root));
        for _ in 0..3 {
            report_scrolling();
            with_tree(|t| {
                crate::tree::layout::layout(t, Size::new(200.0, 100.0), &Theme::default())
            });
        }
    }

    #[test]
    fn the_offset_follows_the_content_and_moves_it() {
        let offset = signal(f32::INFINITY);
        let node = view! {
            Scroll(height: 100, offset: offset) {
                for _row in 0..10 {
                    Stack(size: 40)
                }
            }
        }
        .node();
        settle(node);
        assert_eq!(offset.get(), 300.0, "the end of the content");
        offset.set(120.0);
        assert_eq!(with_tree(|t| t.nodes[node].scroll.y), 120.0);
        offset.set(-5.0);
        report_scrolling();
        assert_eq!(offset.get(), 0.0);
        with_tree(|t| t.scroll_to(node, 30.0));
        report_scrolling();
        assert_eq!(offset.get(), 30.0);
    }

    #[test]
    fn only_rows_in_view_exist() {
        let alive = signal(Vec::new());
        let count = signal(1_000_000);
        let offset = signal(0.0);
        let row = move |i| {
            alive.update(|a| a.push(i));
            on_cleanup(move || alive.update(|a| a.retain(|&row| row != i)));
            view! { Stack(size: 10) }
        };
        let root = view! {
            Column {
                List(count, 10.0, row, height: 100, offset: offset)
            }
        }
        .node();
        let rows = || {
            settle(root);
            let mut rows = alive.get_untracked();
            rows.sort();
            rows
        };
        assert_eq!(rows(), Vec::from_iter(0..10));
        offset.set(5005.0);
        assert_eq!(rows(), Vec::from_iter(500..511));
        let content = with_tree(|t| {
            let list = t.nodes[root].children[0];
            let content = t.nodes[list].children[0];
            let row = t.nodes[content].children[0];
            t.nodes[row].rect
        });
        assert_eq!(content.size, Rect::new(0.0, 0.0, 200.0, 10.0).size);
        count.set(3);
        assert_eq!(rows(), [0, 1, 2]);
        assert_eq!(offset.get(), 0.0);
        count.set(0);
        assert!(rows().is_empty());
    }
}
