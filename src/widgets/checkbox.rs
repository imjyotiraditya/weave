//! Boxes to tick.

use crate::color::Color;
use crate::geometry::Point;
use crate::graphics::paint::PaintContext;
use crate::reactive::Signal;
use crate::tree::style::Align;
use crate::tree::{Kind, describe_kind, describe_selected};
use crate::view;
use crate::views::{Canvas, IntoProp, Row, Text, View, node_widget};

const SIDE: f32 = 20.0;
const RADIUS: f32 = 6.0;
/// Taller than the box, to make it easy to hit.
const TOUCH_HEIGHT: f32 = 32.0;

node_widget!(
    /// A box with a label, bound to a boolean signal that a click on either
    /// toggles.
    ///
    /// ```
    /// # use ruthless::prelude::*;
    /// let updates = signal(true);
    /// view! { Checkbox(updates, "Install updates") };
    /// ```
    Checkbox
);

impl Checkbox {
    /// A checkbox that shows and changes `checked`.
    pub fn new(checked: Signal<bool>, label: impl IntoProp<String>) -> Self {
        let node = view! {
            Row(
                gap: 10,
                min_height: TOUCH_HEIGHT,
                align: Align::Center,
                // The box tints itself.
                highlight: Color::TRANSPARENT,
                on_click: move || checked.update(|v| *v = !*v),
            ) {
                Canvas(checked, |cx, &checked| tick(cx, checked), width: SIDE, height: SIDE)
                Text(label)
            }
        }
        .node();
        describe_kind(node, Kind::CheckBox);
        describe_selected(node, (move || Some(checked.get())).into_prop());
        Self { node }
    }
}

fn tick(cx: &mut PaintContext<'_>, checked: bool) {
    let c = cx.theme().colors.clone();
    let area = cx.bounds();
    if !checked {
        cx.fill_rect(area, RADIUS, c.surface);
        cx.stroke_rect(area, RADIUS, 1.5, c.border_strong);
        return;
    }
    cx.fill_rect(area, RADIUS, c.accent);
    let at = |x: f32, y: f32| area.origin + Point::new(x, y);
    let points = [at(5.5, 10.5), at(8.8, 13.7), at(14.5, 6.8)];
    cx.line(&points, 2.0, c.on_accent);
}
