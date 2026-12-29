//! One node of the tree.

use std::rc::Rc;

use super::NodeId;
use super::element::Element;
use super::style::{Layout, Style};
use crate::app::input::PointerEvent;
use crate::geometry::{Constraints, Point, Rect, Size};
use crate::graphics::scene::Painted;

pub(crate) type ClickHandler = Rc<dyn Fn()>;
pub(crate) type PointerHandler = Rc<dyn Fn(PointerEvent)>;
/// Receives how far the content is scrolled and how much of it fits in view,
/// along the scrolling axis.
pub(crate) type ScrollHandler = Rc<dyn Fn(f32, f32)>;

pub(crate) struct Node {
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub style: Style,
    pub element: Box<dyn Element>,
    /// Position relative to the parent's origin, written by the parent's layout.
    pub offset: Point,
    pub size: Size,
    /// Absolute position in layout space (before scrolling).
    pub rect: Rect,
    /// The area it and every descendant cover, for finding what was touched.
    pub bounds: Rect,
    /// Size of the children along a scrolling axis.
    pub content_size: Size,
    pub cache: Option<(Constraints, Size)>,
    pub layout_dirty: bool,
    /// Re-measured since the last placement, so descendants must be placed again.
    pub needs_place: bool,
    pub scroll: Point,
    pub pressed: bool,
    pub hovered: bool,
    pub on_click: Option<ClickHandler>,
    pub on_pointer: Option<PointerHandler>,
    pub on_scroll: Option<ScrollHandler>,
    /// Must be drawn again.
    pub paint_dirty: bool,
    /// Some descendant must be drawn again.
    pub child_dirty: bool,
    /// What it looks like; absent while neither it nor any descendant shows.
    pub painted: Option<Painted>,
}

impl Node {
    pub fn new(element: Box<dyn Element>, style: Style) -> Self {
        Self {
            parent: None,
            children: Vec::new(),
            style,
            element,
            offset: Point::ZERO,
            size: Size::ZERO,
            rect: Rect::ZERO,
            bounds: Rect::ZERO,
            content_size: Size::ZERO,
            cache: None,
            layout_dirty: true,
            needs_place: true,
            scroll: Point::ZERO,
            pressed: false,
            hovered: false,
            on_click: None,
            on_pointer: None,
            on_scroll: None,
            paint_dirty: true,
            child_dirty: true,
            painted: None,
        }
    }

    pub fn is_interactive(&self) -> bool {
        self.on_click.is_some() || self.on_pointer.is_some()
    }

    fn scrolls_sideways(&self) -> bool {
        self.style.layout == Layout::Row
    }

    /// `along` the scrolling axis.
    pub fn scroll_point(&self, along: f32) -> Point {
        if self.scrolls_sideways() {
            Point::new(along, 0.0)
        } else {
            Point::new(0.0, along)
        }
    }

    /// The part of `p` along the scrolling axis.
    pub fn along_scroll(&self, p: Point) -> f32 {
        if self.scrolls_sideways() { p.x } else { p.y }
    }

    /// The offset nearest to `along` that shows only content.
    pub fn limit_scroll(&self, along: f32) -> Point {
        let room = Point::new(
            self.content_size.width - self.size.width,
            self.content_size.height - self.size.height,
        );
        self.scroll_point(along.min(self.along_scroll(room)).max(0.0))
    }
}
