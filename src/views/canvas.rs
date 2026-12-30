//! Free drawing.

use crate::graphics::paint::PaintContext;
use crate::tree::assign;
use crate::tree::element::Element;
use crate::tree::style::Length;
use crate::views::Custom;
use crate::views::{IntoProp, Styled, View, node_widget};

type Draw<T> = Box<dyn Fn(&mut PaintContext<'_>, &T)>;

struct CanvasElement<T> {
    value: Option<T>,
    draw: Draw<T>,
}

impl<T: 'static> Element for CanvasElement<T> {
    fn paint(&self, cx: &mut PaintContext<'_>) {
        if let Some(value) = &self.value {
            (self.draw)(cx, value);
        }
    }
}

node_widget!(
    /// Draws with a function of one value, again only when the value changes.
    ///
    /// It fills its parent unless given a size. Put things that change at
    /// different times on separate canvases: each is redrawn on its own.
    Canvas
);

impl Canvas {
    /// Runs `draw` with the value, and again whenever the value changes.
    pub fn new<T: PartialEq + 'static>(
        value: impl IntoProp<T>,
        draw: impl Fn(&mut PaintContext<'_>, &T) + 'static,
    ) -> Self {
        let element = CanvasElement {
            value: None,
            draw: Box::new(draw),
        };
        let node = Custom::new(element)
            .bind_paint(value, |e: &mut CanvasElement<T>, v| {
                assign(&mut e.value, Some(v))
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .node();
        Self { node }
    }
}
