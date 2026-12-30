//! Geometry primitives in logical pixels.

use std::ops::{Add, Mul, Sub};

/// A point, or an offset, in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(feature = "opengl", derive(bytemuck::Pod, bytemuck::Zeroable))]
#[repr(C)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const ZERO: Self = Self::new(0.0, 0.0);

    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    /// The distance from the origin.
    pub fn length(self) -> f32 {
        self.x.hypot(self.y)
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y
    }

    /// The nearest whole physical pixel. Numbers too large to add up end far
    /// outside of any window.
    pub(crate) fn to_pixel(self, scale: f32) -> [i32; 2] {
        const FAR: f32 = 1e8;
        [self.x, self.y].map(|v| (v * scale).round().clamp(-FAR, FAR) as i32)
    }

    pub(crate) fn cross(self, other: Self) -> f32 {
        self.x * other.y - other.x * self.y
    }

    /// The same direction with length 1, or zero for a zero offset.
    pub(crate) fn normalized(self) -> Self {
        self * (1.0 / self.length().max(f32::MIN_POSITIVE))
    }

    /// Turned by 90 degrees, clockwise on screen.
    pub(crate) fn turned(self) -> Self {
        Self::new(-self.y, self.x)
    }
}

impl Mul<f32> for Point {
    type Output = Self;

    fn mul(self, k: f32) -> Self {
        Self::new(self.x * k, self.y * k)
    }
}

impl Add for Point {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for Point {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

/// A width and height in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    pub const ZERO: Self = Self::new(0.0, 0.0);
    pub const INFINITY: Self = Self::new(f32::INFINITY, f32::INFINITY);

    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

/// An axis-aligned rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub origin: Point,
    pub size: Size,
}

impl Rect {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0, 0.0);

    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            origin: Point::new(x, y),
            size: Size::new(width, height),
        }
    }

    pub const fn from_origin_size(origin: Point, size: Size) -> Self {
        Self { origin, size }
    }

    pub const fn from_center(center: Point, size: Size) -> Self {
        Self::new(
            center.x - size.width / 2.0,
            center.y - size.height / 2.0,
            size.width,
            size.height,
        )
    }

    /// The smallest rectangle containing all `points`.
    pub(crate) fn around(points: impl IntoIterator<Item = Point>) -> Self {
        let (mut low, mut high) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
        for p in points {
            low = [low[0].min(p.x), low[1].min(p.y)];
            high = [high[0].max(p.x), high[1].max(p.y)];
        }
        if low[0] > high[0] {
            return Self::ZERO;
        }
        Self::new(low[0], low[1], high[0] - low[0], high[1] - low[1])
    }

    pub fn x(&self) -> f32 {
        self.origin.x
    }

    pub fn y(&self) -> f32 {
        self.origin.y
    }

    pub fn width(&self) -> f32 {
        self.size.width
    }

    pub fn height(&self) -> f32 {
        self.size.height
    }

    pub fn right(&self) -> f32 {
        self.origin.x + self.size.width
    }

    pub fn bottom(&self) -> f32 {
        self.origin.y + self.size.height
    }

    pub fn center(&self) -> Point {
        Point::new(
            self.origin.x + self.size.width / 2.0,
            self.origin.y + self.size.height / 2.0,
        )
    }

    pub fn is_empty(&self) -> bool {
        self.size.width <= 0.0 || self.size.height <= 0.0
    }

    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x() && p.x < self.right() && p.y >= self.y() && p.y < self.bottom()
    }

    pub fn translate(&self, by: Point) -> Self {
        Self::from_origin_size(self.origin + by, self.size)
    }

    /// Shrinks the rectangle by `insets` on each side.
    pub fn inset(&self, insets: Insets) -> Self {
        Self::new(
            self.x() + insets.left,
            self.y() + insets.top,
            (self.width() - insets.horizontal()).max(0.0),
            (self.height() - insets.vertical()).max(0.0),
        )
    }

    /// Grows the rectangle by `by` on each side. An empty rectangle stays empty.
    pub fn outset(&self, by: f32) -> Self {
        if self.is_empty() || by == 0.0 {
            return *self;
        }
        Self::new(
            self.x() - by,
            self.y() - by,
            self.width() + 2.0 * by,
            self.height() + 2.0 * by,
        )
    }

    /// Scales position and size by `k`.
    pub fn scale(&self, k: f32) -> Self {
        Self::new(
            self.x() * k,
            self.y() * k,
            self.width() * k,
            self.height() * k,
        )
    }

    /// Whether all of `other` is inside.
    pub(crate) fn covers(&self, other: &Rect) -> bool {
        self.x() <= other.x()
            && self.y() <= other.y()
            && self.right() >= other.right()
            && self.bottom() >= other.bottom()
    }

    /// The overlapping area, or `None` when the rectangles do not overlap.
    pub fn intersection(&self, other: &Rect) -> Option<Rect> {
        let x0 = self.x().max(other.x());
        let y0 = self.y().max(other.y());
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        (x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        self.intersection(other).is_some()
    }

    /// The smallest rectangle containing both. Empty rectangles are ignored.
    pub fn union(&self, other: &Rect) -> Rect {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let x0 = self.x().min(other.x());
        let y0 = self.y().min(other.y());
        let x1 = self.right().max(other.right());
        let y1 = self.bottom().max(other.bottom());
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    /// Expands the rectangle outwards to whole pixels.
    pub fn round_out(&self) -> Rect {
        let x0 = self.x().floor();
        let y0 = self.y().floor();
        Rect::new(x0, y0, self.right().ceil() - x0, self.bottom().ceil() - y0)
    }
}

/// Space on each side of a box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Insets {
    pub const ZERO: Self = Self::all(0.0);

    pub const fn all(v: f32) -> Self {
        Self {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }

    pub const fn symmetric(horizontal: f32, vertical: f32) -> Self {
        Self {
            top: vertical,
            right: horizontal,
            bottom: vertical,
            left: horizontal,
        }
    }

    pub(crate) fn mirrored(self) -> Self {
        Self {
            left: self.right,
            right: self.left,
            ..self
        }
    }

    pub fn horizontal(&self) -> f32 {
        self.left + self.right
    }

    pub fn vertical(&self) -> f32 {
        self.top + self.bottom
    }
}

/// Per-corner radii, named after the reading direction.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corners {
    pub top_start: f32,
    pub top_end: f32,
    pub bottom_end: f32,
    pub bottom_start: f32,
}

impl Corners {
    pub const ZERO: Self = Self::all(0.0);

    pub const fn all(r: f32) -> Self {
        Self {
            top_start: r,
            top_end: r,
            bottom_end: r,
            bottom_start: r,
        }
    }

    pub fn is_zero(&self) -> bool {
        *self == Self::ZERO
    }

    pub(crate) fn mirrored(self) -> Self {
        Self {
            top_start: self.top_end,
            top_end: self.top_start,
            bottom_end: self.bottom_start,
            bottom_start: self.bottom_end,
        }
    }

    /// Limits each radius to half the smaller side of `size`.
    pub fn clamp(&self, size: Size) -> Self {
        let max = size.width.min(size.height) / 2.0;
        self.map(|r| r.min(max))
    }

    pub(crate) fn map(&self, f: impl Fn(f32) -> f32) -> Self {
        Self {
            top_start: f(self.top_start),
            top_end: f(self.top_end),
            bottom_end: f(self.bottom_end),
            bottom_start: f(self.bottom_start),
        }
    }
}

impl From<f32> for Corners {
    fn from(r: f32) -> Self {
        Self::all(r)
    }
}

/// Size limits a parent places on a child, as in Compose and Flutter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constraints {
    pub min: Size,
    pub max: Size,
}

impl Constraints {
    /// Exactly `size`.
    pub fn tight(size: Size) -> Self {
        Self {
            min: size,
            max: size,
        }
    }

    /// Anything from zero up to `max`.
    pub fn loose(max: Size) -> Self {
        Self {
            min: Size::ZERO,
            max,
        }
    }

    /// Clamps `size` into these constraints.
    pub fn constrain(&self, size: Size) -> Size {
        Size::new(
            size.width
                .clamp(self.min.width, self.max.width.max(self.min.width)),
            size.height
                .clamp(self.min.height, self.max.height.max(self.min.height)),
        )
    }

    /// The constraints left for content inside `insets`.
    pub fn deflate(&self, insets: Insets) -> Self {
        let shrink = |v: f32, by: f32| (v - by).max(0.0);
        Self {
            min: Size::new(
                shrink(self.min.width, insets.horizontal()),
                shrink(self.min.height, insets.vertical()),
            ),
            max: Size::new(
                shrink(self.max.width, insets.horizontal()),
                shrink(self.max.height, insets.vertical()),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn union_skips_empty() {
        let a = Rect::new(10.0, 10.0, 5.0, 5.0);
        assert_eq!(Rect::ZERO.union(&a), a);
        assert_eq!(
            a.union(&Rect::new(0.0, 0.0, 2.0, 2.0)),
            Rect::new(0.0, 0.0, 15.0, 15.0)
        );
    }

    #[test]
    fn intersection_of_disjoint_is_none() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert!(a.intersection(&Rect::new(10.0, 0.0, 5.0, 5.0)).is_none());
        assert_eq!(
            a.intersection(&Rect::new(5.0, 5.0, 10.0, 10.0)),
            Some(Rect::new(5.0, 5.0, 5.0, 5.0))
        );
    }

    #[test]
    fn constraints_deflate_and_constrain() {
        let c = Constraints::loose(Size::new(100.0, f32::INFINITY)).deflate(Insets::all(10.0));
        assert_eq!(c.max.width, 80.0);
        assert!(c.max.height.is_infinite());
        assert_eq!(c.constrain(Size::new(200.0, 50.0)), Size::new(80.0, 50.0));
    }
}
