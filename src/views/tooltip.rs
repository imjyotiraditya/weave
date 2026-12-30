//! Hints that show while the mouse rests on a view.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use super::{IntoProp, Prop, Stack, Text, View};
use crate::geometry::Point;
use crate::reactive::timer::timer;
use crate::reactive::{Scope, Signal, signal};
use crate::theme::{TextRole, theme};
use crate::tree::{NodeId, Popup, describe_tooltip, with_tree};
use crate::view;

/// How long the mouse has to rest.
const DELAY: Duration = Duration::from_millis(500);
const MAX_WIDTH: f32 = 320.0;

pub(crate) fn add_tooltip(node: NodeId, text: Prop<String>) {
    let shown_text = signal(String::new());
    text.forward(shown_text);
    describe_tooltip(node, shown_text.into_prop());

    let owner = Scope::current();
    let shown = Rc::new(Cell::new(None::<Scope>));
    let show = timer({
        let shown = Rc::clone(&shown);
        move || {
            if shown_text.with_untracked(String::is_empty) {
                return;
            }
            let scope = owner.child();
            scope.run(|| open(node, shown_text));
            shown.set(Some(scope));
        }
    });
    let on_hover = move |inside| {
        if inside {
            show.start(DELAY);
        } else {
            show.stop();
            if let Some(scope) = shown.take() {
                scope.dispose();
            }
        }
    };
    with_tree(|t| t.on_hover.insert(node, Rc::new(on_hover)));
}

fn open(beside: NodeId, text: Signal<String>) {
    let content = view! {
        Stack(
            padding_horizontal: 10,
            padding_vertical: 6,
            max_width: MAX_WIDTH,
            corners: 6,
            background: || theme().colors.text,
            offset: Point::ZERO,
        ) {
            Text(text, style: TextRole::Small, color: || theme().colors.background)
        }
    };
    let content = content.node();
    with_tree(|t| {
        if let Some(root) = t.root {
            t.append(root, content);
            t.popups.push(Popup::new(content, beside));
        }
    });
}
