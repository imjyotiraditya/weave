//! The interface between the tree and what a node draws.

use std::any::Any;

use crate::geometry::Size;
use crate::graphics::paint::PaintContext;
use crate::theme::Theme;

/// What a node measures and draws.
///
/// The tree owns layout, decoration (background, border) and input; an
/// element only reports its content size and paints its content. Implement
/// it for custom drawing and wrap the node in a widget type.
pub trait Element: Any {
    /// The size of the content given the space available, excluding padding.
    /// Containers leave this at the default and size to their children.
    fn measure(&mut self, theme: &Theme, available: Size) -> Size {
        let _ = (theme, available);
        Size::ZERO
    }

    /// Draws the content inside `cx.bounds()`.
    fn paint(&self, cx: &mut PaintContext<'_>) {
        let _ = cx;
    }

    /// Advances a running animation by `dt` seconds. Returns whether it is
    /// still running; the node is repainted after every step.
    fn animate(&mut self, dt: f32) -> bool {
        let _ = dt;
        false
    }

    /// Whether [`animate`](Self::animate) needs to be called.
    fn is_animating(&self) -> bool {
        false
    }
}

impl dyn Element {
    pub(crate) fn downcast_ref<E: Element>(&self) -> Option<&E> {
        (self as &dyn Any).downcast_ref()
    }

    pub(crate) fn downcast_mut<E: Element>(&mut self) -> Option<&mut E> {
        (self as &mut dyn Any).downcast_mut()
    }
}

/// An element that draws nothing; used by containers.
pub(crate) struct Empty;

impl Element for Empty {}
