//! Content shown only while a condition holds.

use std::cell::Cell;
use std::rc::Rc;

use super::Fragment;
use crate::reactive::{Scope, effect};
use crate::tree::with_tree;
use crate::views::{View, node_widget};

node_widget!(
    /// Shows one of two views depending on a condition.
    ///
    /// The shown branch is built in its own scope and disposed, with all its
    /// state, when the condition changes. While the condition stays the same
    /// nothing is rebuilt. `view!` writes it as `if condition { .. } else { .. }`.
    Show
);

impl Show {
    /// Shows what `then` builds while `when` returns true, else what `otherwise` builds.
    pub fn new<A: View, B: View>(
        when: impl Fn() -> bool + 'static,
        then: impl Fn() -> A + 'static,
        otherwise: impl Fn() -> B + 'static,
    ) -> Self {
        let node = Fragment::new().node();
        let owner = Scope::current();
        let shown: Rc<Cell<Option<(bool, Scope)>>> = Rc::default();
        effect(move || {
            let value = when();
            if let Some((current, scope)) = shown.get() {
                if current == value {
                    return;
                }
                scope.dispose();
            }
            let scope = owner.child();
            let child = scope.run(|| {
                if value {
                    then().node()
                } else {
                    otherwise().node()
                }
            });
            with_tree(|t| t.append(node, child));
            shown.set(Some((value, scope)));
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
    fn switches_branches_and_places_them() {
        let on = signal(false);
        let root = view! {
            Column {
                Stack(size: 10)
                if on.get() {
                    Stack(size: 30)
                } else {
                    Stack(size: 20)
                }
            }
        }
        .node();
        assert_eq!(flow_rects(root)[1], Rect::new(0.0, 10.0, 20.0, 20.0));
        on.set(true);
        let rects = flow_rects(root);
        assert_eq!(rects.len(), 2);
        assert_eq!(rects[1], Rect::new(0.0, 10.0, 30.0, 30.0));
    }
}
