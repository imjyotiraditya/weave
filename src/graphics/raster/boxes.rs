//! Filled rectangles with round corners.

use std::ops::Range;

use super::Target;
use super::color::{blend, fill_row, over, pack};
use crate::geometry::Rect;
use crate::graphics::batch::RoundBox;

/// Fills a box. Pixels at its outline get the share of the colour that is
/// inside them, as from the soft edges of a shape made of triangles.
pub fn draw_box(shape: &RoundBox, clip: Rect, target: &mut Target<'_>) {
    let [left, top, right, bottom] = target.clip(clip);
    let rect = shape.rect.scale(target.scale);
    let color = pack(shape.color);
    let corners = &shape.corners;
    let radius = |r: f32| r * target.scale;
    let start = Side {
        at: rect.x(),
        inwards: 1.0,
        above: radius(corners.top_start),
        below: radius(corners.bottom_start),
    };
    let end = Side {
        at: rect.right(),
        inwards: -1.0,
        above: radius(corners.top_end),
        below: radius(corners.bottom_end),
    };
    // Whole numbers inside the window, as fractions are cut off.
    let within = |v: f32, low: i64, high: i64| v.clamp(low as f32, high as f32) as i64;
    let row_at = |y: i64| {
        let middle = y as f32 + 0.5;
        let tall = overlap(middle, rect.y(), rect.bottom());
        let (start, end) = (start.on_row(middle, &rect), end.on_row(middle, &rect));
        let first = within(start.first, left, right);
        let last = within(end.first.ceil(), left, right).max(first);
        let solid = within(start.solid.ceil(), first, last);
        Row {
            all: first..last,
            solid: solid..within(end.solid, solid, last),
            color: faded(color, tall),
            tall,
            sides: [start, end],
        }
    };
    let rows = within(rect.y(), top, bottom)..within(rect.bottom().ceil(), top, bottom);
    // Between the corners all rows are the same.
    let straight = rect.y() + start.above.max(end.above) + 0.5
        ..rect.bottom() - start.below.max(end.below) - 0.5;
    let mut same = None;
    for y in rows {
        let row = if straight.contains(&(y as f32)) && straight.contains(&(y as f32 + 1.0)) {
            same.get_or_insert_with(|| row_at(y))
        } else {
            &row_at(y)
        };
        let pixels = target.row(y, &row.all);
        let at = |x: i64| (x - row.all.start) as usize;
        for x in (row.all.start..row.solid.start).chain(row.solid.end..row.all.end) {
            let under = &mut pixels[at(x)];
            *under = over(*under, faded(color, row.share(x, &rect)));
        }
        fill_row(
            &mut pixels[at(row.solid.start)..at(row.solid.end)],
            row.color,
        );
    }
}

/// The part of a box in one row of pixels.
struct Row {
    all: Range<i64>,
    /// The pixels no less covered than the row is.
    solid: Range<i64>,
    /// The colour of those.
    color: u32,
    /// How much of the row is inside the box.
    tall: f32,
    sides: [SideOfRow; 2],
}

impl Row {
    /// How much of a pixel is covered.
    fn share(&self, x: i64, rect: &Rect) -> f32 {
        let middle = x as f32 + 0.5;
        let share = self.tall * overlap(middle, rect.x(), rect.right());
        let sides = self.sides.iter().map(|side| side.share(middle));
        sides.fold(share, f32::min)
    }
}

/// How much of the pixel around `middle` is between two edges.
fn overlap(middle: f32, low: f32, high: f32) -> f32 {
    ((middle + 0.5).min(high) - (middle - 0.5).max(low)).clamp(0.0, 1.0)
}

fn faded(color: u32, share: f32) -> u32 {
    blend(0, color, (share * 256.0 + 0.5) as u32)
}

/// The left or right side of a box, in pixels.
struct Side {
    at: f32,
    /// The direction to the inside.
    inwards: f32,
    /// Radii of the corners at its ends.
    above: f32,
    below: f32,
}

/// Where a side is in one row.
struct SideOfRow {
    /// Where the row starts to be covered, and where it is no less covered
    /// than further inside.
    first: f32,
    solid: f32,
    /// The middle of the corner circle, its radius and the way there from the
    /// row; none beside the straight part.
    arc: Option<(f32, f32, f32)>,
    inwards: f32,
}

impl Side {
    fn on_row(&self, middle: f32, rect: &Rect) -> SideOfRow {
        let from_top = rect.y() + self.above - middle;
        let from_bottom = middle - (rect.bottom() - self.below);
        let (radius, down) = if from_top > 0.0 {
            (self.above, from_top)
        } else {
            (self.below, from_bottom)
        };
        if down <= 0.0 {
            return SideOfRow {
                first: self.at,
                solid: self.at,
                arc: None,
                inwards: self.inwards,
            };
        }
        let center = self.at + self.inwards * radius;
        // Half a pixel to both sides of the outline.
        let reach = |radius: f32| (radius * radius - down * down).max(0.0).sqrt();
        SideOfRow {
            first: center - self.inwards * (reach(radius + 0.5) + 0.5),
            solid: center - self.inwards * (reach((radius - 0.5).max(0.0)) - 0.5),
            arc: Some((center, radius, down)),
            inwards: self.inwards,
        }
    }
}

impl SideOfRow {
    fn share(&self, middle: f32) -> f32 {
        match self.arc {
            Some((center, radius, down)) if (center - middle) * self.inwards > 0.0 => {
                let across = center - middle;
                let distance = (across * across + down * down).sqrt();
                (radius + 0.5 - distance).clamp(0.0, 1.0)
            }
            _ => 1.0,
        }
    }
}
