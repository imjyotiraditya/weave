//! Layout and decoration properties of a node.

use crate::color::Color;
use crate::geometry::{Corners, Insets, Point};

/// How a node arranges its children.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    /// Children in a vertical line.
    #[default]
    Column,
    /// Children in a horizontal line.
    Row,
    /// Children on top of each other.
    Stack,
    /// No box of its own: the children take part in the parent's layout.
    Contents,
}

/// A size along one axis.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Length {
    /// Fit the content.
    #[default]
    Auto,
    /// A fixed number of logical pixels.
    Px(f32),
    /// All the space the parent offers.
    Fill,
}

impl From<f32> for Length {
    fn from(v: f32) -> Self {
        Self::Px(v)
    }
}

impl From<i32> for Length {
    fn from(v: i32) -> Self {
        Self::Px(v as f32)
    }
}

/// Placement of children across the layout axis (or both axes in a stack).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    /// At the left or the top; for a row in a right-to-left interface, on the right.
    #[default]
    Start,
    /// In the middle.
    Center,
    /// At the side opposite to the start.
    End,
    /// Fill the cross axis.
    Stretch,
}

impl Align {
    /// How much of the free space comes before the child.
    pub(crate) fn share_before(self) -> f32 {
        match self {
            Self::Start | Self::Stretch => 0.0,
            Self::Center => 0.5,
            Self::End => 1.0,
        }
    }
}

/// Distribution of free space along the layout axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Justify {
    /// At the start.
    #[default]
    Start,
    /// In the middle.
    Center,
    /// At the end.
    End,
    /// Between the children, none at the ends.
    SpaceBetween,
    /// Around the children, half as much at the ends.
    SpaceAround,
    /// Between the children and as much at the ends.
    SpaceEvenly,
}

/// A border drawn inside the node's bounds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Border {
    /// Thickness in logical pixels.
    pub width: f32,
    /// Colour of the line.
    pub color: Color,
}

impl Border {
    /// A border of this thickness and colour.
    pub const fn new(width: f32, color: Color) -> Self {
        Self { width, color }
    }
}

/// Every layout and decoration property a node has.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    /// How the children are arranged.
    pub layout: Layout,
    /// Width, within the limits below.
    pub width: Length,
    /// Height, within the limits below.
    pub height: Length,
    /// The least width.
    pub min_width: f32,
    /// The least height.
    pub min_height: f32,
    /// The most width.
    pub max_width: f32,
    /// The most height.
    pub max_height: f32,
    /// Space inside the edges.
    pub padding: Insets,
    /// Space between adjacent children.
    pub gap: f32,
    /// Share of the parent's free space along its axis; 0 means none.
    pub weight: f32,
    /// What happens to free space along the layout axis.
    pub justify: Justify,
    /// Where children are across the layout axis.
    pub align: Align,
    /// Overrides the parent's `align` for this node.
    pub align_self: Option<Align>,
    /// Takes the node out of the flow and places it at this offset from the
    /// parent's content box.
    pub offset: Option<Point>,
    /// Scrolls the content along the layout axis.
    pub scroll: bool,
    /// Clips the children to the node's rectangle, not to its rounded corners.
    pub clip: bool,
    /// Colour behind the content.
    pub background: Color,
    /// Corner radii of the background and the border.
    pub corners: Corners,
    /// A line inside the edges.
    pub border: Option<Border>,
    /// Moves the node and its children on screen without a new layout. Neither
    /// this nor `opacity` draws anything again, so both suit animation.
    pub translate: Point,
    /// Applies to the node and its children.
    pub opacity: f32,
    /// If not, the node and its children are faded and take no input.
    pub enabled: bool,
    /// Height above the surface below, in logical pixels; casts a shadow.
    pub elevation: f32,
    /// Colour of the translucent overlay on an interactive node while it is
    /// hovered or pressed. Defaults to the theme's text colour; transparent
    /// turns it off for elements that draw their own.
    pub highlight: Option<Color>,
}

impl Style {
    /// How far the node's shadow reaches past its rectangle.
    pub(crate) fn shadow_outset(&self) -> f32 {
        if self.elevation > 0.0 {
            (self.elevation * 4.0 + 4.0).ceil()
        } else {
            0.0
        }
    }
}

impl Default for Style {
    fn default() -> Self {
        Self {
            layout: Layout::Column,
            width: Length::Auto,
            height: Length::Auto,
            min_width: 0.0,
            min_height: 0.0,
            max_width: f32::INFINITY,
            max_height: f32::INFINITY,
            padding: Insets::ZERO,
            gap: 0.0,
            weight: 0.0,
            justify: Justify::Start,
            align: Align::Start,
            align_self: None,
            offset: None,
            scroll: false,
            clip: false,
            background: Color::TRANSPARENT,
            corners: Corners::ZERO,
            border: None,
            translate: Point::ZERO,
            opacity: 1.0,
            enabled: true,
            elevation: 0.0,
            highlight: None,
        }
    }
}
