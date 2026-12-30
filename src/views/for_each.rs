//! Content repeated for each item of a collection.

use std::cell::Cell;
use std::rc::Rc;

use super::Fragment;
use crate::reactive::{Scope, effect};
use crate::tree::with_tree;
use crate::views::{View, node_widget};

node_widget!(
    /// Builds a view for each item of a collection.
    ///
    /// When a signal read while producing the collection changes, the views
    /// are rebuilt. `view!` writes it as `for item in items { .. }`.
    For
);

impl For {
    /// Runs `view` for every item that `each` returns.
    pub fn new<I, T, V>(each: impl Fn() -> I + 'static, view: impl Fn(T) -> V + 'static) -> Self
    where
        I: IntoIterator<Item = T>,
        V: View,
    {
        // Every item is rebuilt on change. Keyed reconciliation would pay off
        // only for long lists that change often.
        let node = Fragment::new().node();
        let owner = Scope::current();
        let built: Rc<Cell<Option<Scope>>> = Rc::default();
        effect(move || {
            let items = each();
            if let Some(scope) = built.take() {
                scope.dispose();
            }
            let scope = owner.child();
            let children: Vec<_> =
                scope.run(|| items.into_iter().map(|i| view(i).node()).collect());
            with_tree(|t| children.into_iter().for_each(|c| t.append(node, c)));
            built.set(Some(scope));
        });
        Self { node }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Rect;
    use crate::reactive::signal;
    use crate::test_layout::flow_rects;
    use crate::view;
    use crate::views::{Column, Stack};

    #[test]
    fn rebuilds_and_places_new_items() {
        let items = signal(vec![1, 2]);
        let root = view! {
            Column {
                for _item in items.get() {
                    Stack(size: 10)
                }
            }
        }
        .node();
        assert_eq!(flow_rects(root).len(), 2);

        items.update(|v| v.push(3));
        let rects = flow_rects(root);
        assert_eq!(rects.len(), 3);
        assert_eq!(rects[2], Rect::new(0.0, 20.0, 10.0, 10.0));
    }
}
