//! Bars that show how far something is.

use crate::color::Color;
use crate::geometry::{Rect, Size};
use crate::graphics::paint::PaintContext;
use crate::theme::Theme;
use crate::tree::element::Element;
use crate::tree::style::{Length, Style};
use crate::tree::{Invalidate, Tree, assign, bind_element};
use crate::views::{IntoProp, Styled, node_widget};

pub(crate) struct ProgressElement {
    /// From 0.0 to 1.0.
    pub value: f32,
    color: Option<Color>,
}

impl Element for ProgressElement {
    fn measure(&mut self, theme: &Theme, _: Size) -> Size {
        Size::new(0.0, theme.components.slider.track_height)
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let area = cx.bounds();
        let radius = area.height() / 2.0;
        let (track, accent) = (cx.theme().colors.surface_sunken, cx.theme().colors.accent);
        cx.fill_rect(area, radius, track);
        let width = area.width() * self.value;
        if width > 0.0 {
            // At least a dot, or the round ends would not fit.
            let width = width.max(area.height());
            let x = if cx.theme().right_to_left {
                area.right() - width
            } else {
                area.x()
            };
            let done = Rect::new(x, area.y(), width, area.height());
            cx.fill_rect(done, radius, self.color.unwrap_or(accent));
        }
    }
}

node_widget!(
    /// A bar that shows how far something is, from 0.0 to 1.0. It fills the width
    /// it is given.
    Progress
);

impl Progress {
    /// A bar filled up to `value`, from 0 to 1.
    pub fn new(value: impl IntoProp<f32>) -> Self {
        let element = ProgressElement {
            value: 0.0,
            color: None,
        };
        let node = Tree::create(Box::new(element), Style::default());
        bind_element(
            node,
            value.into_prop(),
            Invalidate::Paint,
            |e: &mut ProgressElement, v| assign(&mut e.value, v.clamp(0.0, 1.0)),
        );
        Self { node }.width(Length::Fill)
    }

    /// Colour of the part that is done. Defaults to the accent.
    pub fn color(self, color: impl IntoProp<Color>) -> Self {
        bind_element(
            self.node,
            color.into_prop(),
            Invalidate::Paint,
            |e: &mut ProgressElement, v| assign(&mut e.color, Some(v)),
        );
        self
    }
}
