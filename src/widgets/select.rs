//! A choice among options in a list that opens.

use std::rc::Rc;

use winit::keyboard::{Key, NamedKey};

use crate::app::keyboard::KeyEvent;
use crate::color::Color;
use crate::geometry::{Corners, Point, Rect, Size};
use crate::graphics::paint::PaintContext;
use crate::reactive::{Signal, signal};
use crate::theme::theme;
use crate::tree::style::{Align, Border, Length};
use crate::tree::{NodeId, describe_selected, focus, with_tree};
use crate::view;
use crate::views::layer::{Layer, layer};
use crate::views::{Canvas, Fragment, Prop, Row, Scroll, Styled, Text, View, node_view};

/// Space between the field and its list, and between the list and the edges of
/// the window.
const GAP: f32 = 4.0;
/// Space around the options in the list, enough to show which has the focus.
const INSET: f32 = 6.0;

/// A field that shows the selected option and opens a list to pick another. It is
/// bound to a signal holding the selected value and fills the width it is given.
///
/// ```
/// # use whiplash::prelude::*;
/// let output = signal(1);
/// view! { Select(output, options: [(1, "Speakers"), (2, "Headphones")]) };
/// ```
///
/// With the keyboard Enter opens the list, the arrow keys move through it and
/// Escape closes it.
pub struct Select<T: 'static> {
    node: NodeId,
    options: Signal<Vec<(T, String)>>,
}

node_view!(Select<T: 'static>);

impl<T: Copy + PartialEq + 'static> Select<T> {
    pub fn new(selected: Signal<T>) -> Self {
        let options = signal(Vec::<(T, String)>::new());
        let open = signal(false);
        let label = move || {
            let now = selected.get();
            options.with(|options| {
                let option = options.iter().find(|(value, _)| *value == now);
                option.map(|(_, label)| label.clone()).unwrap_or_default()
            })
        };
        let field = view! {
            Row(
                width: Length::Fill,
                height: || Length::Px(theme().components.text_input.height),
                gap: 8,
                align: Align::Center,
                padding_horizontal: || theme().components.text_input.padding_x,
                corners: || Corners::all(theme().components.text_input.radius),
                background: || theme().colors.surface,
                border: || Border::new(1.0, theme().colors.border_strong),
                on_click: move || open.set(true),
            ) {
                Text(label, style: || theme().components.text_input.text, max_lines: 1, weight: 1)
                Canvas((), |cx, ()| arrow(cx), width: 12, height: 12)
            }
        };
        let node = field.node();
        let list = view! {
            if open.get() {
                (open_list(node, options, selected, open))
            }
        };
        crate::views::append(node, list);
        Self { node, options }
    }

    /// The values to choose from, each with its label.
    pub fn options<L: Into<String>>(self, options: impl IntoIterator<Item = (T, L)>) -> Self {
        let options = options.into_iter();
        self.options.set(
            options
                .map(|(value, label)| (value, label.into()))
                .collect(),
        );
        self
    }
}

fn arrow(cx: &mut PaintContext<'_>) {
    let (c, color) = (cx.bounds().center(), cx.theme().colors.text_muted);
    let at = |x: f32, y: f32| Point::new(c.x + x, c.y + y);
    cx.line(&[at(-4.5, -2.0), at(0.0, 2.5), at(4.5, -2.0)], 1.5, color);
}

/// Opens the list below `field`, or above it where there is more room.
fn open_list<T: Copy + PartialEq + 'static>(
    field: NodeId,
    options: Signal<Vec<(T, String)>>,
    selected: Signal<T>,
    open: Signal<bool>,
) -> NodeId {
    let close = move || open.set(false);
    let Layer {
        place,
        node,
        by_keyboard,
    } = layer(Rc::new(close));
    let options = options.get_untracked();
    let now = selected.get_untracked();
    let row_height = theme().components.text_input.height;
    let wanted = options.len() as f32 * row_height + 2.0 * INSET;
    let area = with_tree(|t| {
        let window = t.nodes[t.root?].size;
        let size = t.nodes[field].size;
        let mut at = Rect::from_origin_size(t.screen_origin(field)?, size);
        if theme().right_to_left {
            // Offsets count from the start of the window.
            at.origin.x = window.width - at.right();
        }
        Some(beside(at, wanted, window))
    });
    let area = area.unwrap_or_default();

    let option = move |(value, label): (T, String)| {
        let chosen = value == now;
        let row = view! {
            Row(
                width: Length::Fill,
                height: row_height,
                align: Align::Center,
                padding_horizontal: || theme().components.text_input.padding_x - INSET,
                corners: || Corners::all(theme().components.text_input.radius - INSET),
                background: move || {
                    if chosen { theme().colors.accent_soft } else { Color::TRANSPARENT }
                },
                on_click: move || {
                    selected.set(value);
                    close();
                },
            ) {
                Text(
                    label,
                    style: || theme().components.text_input.text,
                    color: move || {
                        let c = &theme().colors;
                        if chosen { c.accent } else { c.text }
                    },
                    max_lines: 1,
                )
            }
        }
        .node();
        describe_selected(row, Prop::Static(Some(chosen)));
        if chosen {
            with_tree(|t| t.return_focus(row, by_keyboard));
        }
        row
    };
    let list = view! {
        Scroll(
            width: area.width(),
            height: area.height(),
            padding: INSET,
            corners: || Corners::all(theme().components.text_input.radius),
            background: || theme().colors.surface,
            border: || Border::new(1.0, theme().colors.border),
            elevation: 8,
            highlight: Color::TRANSPARENT,
            // Keeps presses between the options from the layer around the list.
            on_pointer: |_| {},
            on_key: move_through,
        ) {
            (Fragment::new().children(options.into_iter().map(option)))
        }
    };
    crate::views::append(node, list.node().offset(area.origin));
    place
}

/// Moves the focus with the arrow keys.
fn move_through(event: &KeyEvent) -> bool {
    let forward = match event.key {
        _ if !event.pressed => return false,
        Key::Named(NamedKey::ArrowDown) => true,
        Key::Named(NamedKey::ArrowUp) => false,
        _ => return false,
    };
    focus(with_tree(|t| t.focus_beside(forward)), true);
    true
}

/// The area for a list `height` high that belongs to `field`.
fn beside(field: Rect, height: f32, window: Size) -> Rect {
    let below = window.height - field.bottom() - 2.0 * GAP;
    let above = field.y() - 2.0 * GAP;
    let (room, down) = (below.max(above), height <= below || below >= above);
    let height = height.min(room).max(0.0);
    let y = if down {
        field.bottom() + GAP
    } else {
        field.y() - GAP - height
    };
    Rect::new(field.x(), y, field.width(), height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_opens_where_it_fits() {
        let window = Size::new(200.0, 300.0);
        let field = |y| Rect::new(10.0, y, 100.0, 40.0);
        assert_eq!(
            beside(field(20.0), 100.0, window),
            Rect::new(10.0, 64.0, 100.0, 100.0)
        );
        assert_eq!(
            beside(field(250.0), 100.0, window),
            Rect::new(10.0, 146.0, 100.0, 100.0)
        );
        assert_eq!(
            beside(field(100.0), 900.0, window),
            Rect::new(10.0, 144.0, 100.0, 152.0)
        );
    }
}
