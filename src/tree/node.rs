//! One node of the tree.

use std::rc::Rc;

use super::NodeId;
use super::element::Element;
use super::style::{Layout, Style};
use crate::app::input::PointerEvent;
use crate::app::keyboard::{KeyEvent, Preedit};
use crate::geometry::{Constraints, Point, Rect, Size};
use crate::graphics::scene::Painted;

pub(crate) type ClickHandler = Rc<dyn Fn()>;
pub(crate) type PointerHandler = Rc<dyn Fn(PointerEvent)>;
/// Returns whether it used the key.
pub(crate) type KeyHandler = Rc<dyn Fn(&KeyEvent) -> bool>;
pub(crate) type FocusHandler = Rc<dyn Fn(bool)>;
/// Receives how far the content is scrolled and how much of it fits in view,
/// along the scrolling axis.
pub(crate) type ScrollHandler = Rc<dyn Fn(f32, f32)>;

/// How a node that text is typed into works with an input method.
pub(crate) struct Typing {
    pub on_preedit: Rc<dyn Fn(Preedit)>,
    /// The node that shows the text.
    pub field: NodeId,
    /// Finds the caret in the element of `field`, relative to it.
    pub caret: fn(&dyn Element) -> Option<Rect>,
    /// The text is not to be remembered or shown.
    pub secret: bool,
}

/// Space between a node and the line around it that shows the focus.
pub(crate) const RING_GAP: f32 = 2.0;
pub(crate) const RING_WIDTH: f32 = 2.0;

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
    pub on_key: Option<KeyHandler>,
    pub on_focus: Option<FocusHandler>,
    /// Takes the focus although it cannot be clicked.
    pub focusable: bool,
    /// Text is typed into it. It takes the focus when it is pressed.
    pub typing: Option<Typing>,
    /// Has the focus, and shows it.
    pub focus_ring: bool,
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
            on_key: None,
            on_focus: None,
            focusable: false,
            typing: None,
            focus_ring: false,
            paint_dirty: true,
            child_dirty: true,
            painted: None,
        }
    }

    /// Whether it reacts to the pointer.
    pub fn is_interactive(&self) -> bool {
        self.style.enabled && (self.on_click.is_some() || self.on_pointer.is_some())
    }

    pub fn takes_focus(&self) -> bool {
        self.style.enabled && (self.focusable || self.typing.is_some() || self.on_click.is_some())
    }

    /// How far it draws past its rectangle.
    pub fn outset(&self) -> f32 {
        let ring = if self.focus_ring {
            RING_GAP + RING_WIDTH
        } else {
            0.0
        };
        self.style.shadow_outset().max(ring)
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
