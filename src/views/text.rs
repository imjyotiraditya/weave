//! Text.

use crate::color::Color;
use crate::geometry::{Point, Size};
use crate::graphics::paint::PaintContext;
use crate::text::{TextLayout, layout_text};
use crate::theme::{TextStyle, Theme};
use crate::tree::element::Element;
use crate::tree::style::Style;
use crate::tree::{Invalidate, Tree, assign, bind_element};
use crate::views::{IntoProp, node_widget};

#[derive(Default)]
pub(crate) struct TextElement {
    pub text: String,
    style: TextStyle,
    color: Option<Color>,
    max_lines: Option<usize>,
    layout: TextLayout,
}

impl Element for TextElement {
    fn measure(&mut self, theme: &Theme, available: Size) -> Size {
        let font = theme.font(self.style);
        self.layout = layout_text(&self.text, &font, available.width, self.max_lines);
        self.layout.size
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let color = self.color.unwrap_or(cx.theme().colors.text);
        let bounds = cx.bounds();
        let indent = Point::new(self.layout.indent(bounds.width()), 0.0);
        cx.draw_text(&self.layout, bounds.origin + indent, color);
    }
}

node_widget!(
    /// A run of text. It wraps to the available width and breaks at `\n`.
    Text
);

impl Text {
    /// Shows `text`.
    pub fn new(text: impl IntoProp<String>) -> Self {
        let node = Tree::create(Box::new(TextElement::default()), Style::default());
        bind_element(
            node,
            text.into_prop(),
            Invalidate::Layout,
            |e: &mut TextElement, v| assign(&mut e.text, v),
        );
        Self { node }
    }

    /// The type role, with any overrides. Defaults to [`TextRole::Body`](crate::TextRole::Body).
    pub fn style(self, style: impl IntoProp<TextStyle>) -> Self {
        bind_element(
            self.node,
            style.into_prop(),
            Invalidate::Layout,
            |e: &mut TextElement, v| assign(&mut e.style, v),
        );
        self
    }

    /// The text colour. Defaults to the theme's text colour.
    pub fn color(self, color: impl IntoProp<Color>) -> Self {
        bind_element(
            self.node,
            color.into_prop(),
            Invalidate::Paint,
            |e: &mut TextElement, v| assign(&mut e.color, Some(v)),
        );
        self
    }

    /// The most lines shown; the rest is cut off.
    pub fn max_lines(self, lines: impl IntoProp<usize>) -> Self {
        bind_element(
            self.node,
            lines.into_prop(),
            Invalidate::Layout,
            |e: &mut TextElement, v| assign(&mut e.max_lines, Some(v)),
        );
        self
    }
}

impl Default for Text {
    fn default() -> Self {
        Self::new("")
    }
}
