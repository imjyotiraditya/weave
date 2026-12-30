//! Filled rectangles with round corners.

use std::ops::Range;

use super::Target;
use super::color::{blend, fill_row, over, pack};
use crate::geometry::Rect;
use crate::graphics::batch::RoundBox;

/// Corners remembered. One that is animated goes through many.
const MAX_CORNERS: usize = 32;
/// The largest radius remembered, to bound the memory.
const MAX_RADIUS: f32 = 64.0;
/// Past this an `f32` has no fractions, even if the edge had one.
const MAX_EDGE: f32 = 8_388_608.0;

/// The corners of boxes. Many boxes have the same ones, so they are computed
/// once.
#[derive(Default)]
pub struct CornerCache(Vec<Corner>);

/// What a corner looks like depends on nothing else.
#[derive(Clone, Copy, PartialEq)]
struct CornerShape {
    radius: f32,
    /// How much of the outermost column and row is outside of the box.
    outside: [f32; 2],
}

/// A corner, seen from the outermost column and row of its box.
struct Corner {
    shape: CornerShape,
    rows: Vec<CornerRow>,
    /// Any row between this corner and the one on the same side.
    straight: CornerRow,
    shares: Vec<u32>,
}

struct CornerRow {
    /// Pixels outside of the box.
    skip: i64,
    /// How much of the pixels after those is inside, up to 256.
    shares: Range<usize>,
    /// How much of all others is.
    solid: u32,
}

impl CornerShape {
    /// Where the circle has its middle, by column and row.
    fn center(&self) -> [f32; 2] {
        self.outside.map(|outside| outside + self.radius)
    }

    /// The number of columns and rows the corner reaches into. Those past the
    /// middle of the circle belong to the opposite corner.
    fn depth(&self) -> [i64; 2] {
        let [across, down] = self.center();
        let depth = |center: f32, outside: f32| (center - 0.5).max(outside).ceil() as i64;
        [depth(across, self.outside[0]), depth(down, self.outside[1])]
    }
}

impl Corner {
    fn new(shape: CornerShape) -> Self {
        let [left, top] = shape.outside;
        let [columns, rows] = shape.depth();
        // Large enough to have no other edges near.
        let far = 2.0 * (shape.radius + 2.0);
        let rect = Rect::new(left, top, far, far);
        let side = Side {
            at: left,
            inwards: 1.0,
            above: shape.radius,
            below: 0.0,
        };
        let mut shares = Vec::new();
        let mut row_at = |middle: f32| {
            let tall = overlap(middle, rect.y(), rect.bottom());
            let row = side.on_row(middle, &rect);
            let first = row.first.max(0.0) as i64;
            let start = shares.len();
            shares.extend((first..(row.solid.ceil() as i64).min(columns)).map(|x| {
                let middle = x as f32 + 0.5;
                let share = tall * overlap(middle, rect.x(), rect.right());
                to_256(share.min(row.share(middle)))
            }));
            CornerRow {
                skip: first,
                shares: start..shares.len(),
                solid: to_256(tall),
            }
        };
        Self {
            shape,
            rows: (0..rows).map(|y| row_at(y as f32 + 0.5)).collect(),
            straight: row_at(top + shape.radius + 1.0),
            shares,
        }
    }

    /// The row this far from the outermost one, if the corner reaches it.
    fn row(&self, distance: i64) -> Option<&CornerRow> {
        self.rows.get(distance as usize)
    }

    fn shares_in(&self, row: &CornerRow) -> &[u32] {
        &self.shares[row.shares.clone()]
    }
}

impl CornerCache {
    fn find(&mut self, shapes: [CornerShape; 4]) -> [&Corner; 4] {
        if self.0.len() + shapes.len() > MAX_CORNERS {
            self.0.clear();
        }
        let found = shapes.map(|shape| {
            let known = self.0.iter().position(|corner| corner.shape == shape);
            known.unwrap_or_else(|| {
                self.0.push(Corner::new(shape));
                self.0.len() - 1
            })
        });
        found.map(|at| &self.0[at])
    }
}

/// Fills a box. Pixels at its outline get the share of the colour that is
/// inside them, as from the soft edges of a shape made of triangles.
pub fn draw_box(shape: &RoundBox, clip: Rect, corners: &mut CornerCache, target: &mut Target<'_>) {
    let clip = target.clip(clip);
    let rect = shape.rect.scale(target.scale);
    let [x0, y0] = [rect.x(), rect.y()].map(f32::floor);
    let [x1, y1] = [rect.right(), rect.bottom()].map(f32::ceil);
    let c = shape.corners.map(|radius| radius * target.scale);
    let (start, end) = (rect.x() - x0, x1 - rect.right());
    let (above, below) = (rect.y() - y0, y1 - rect.bottom());
    let shapes = [
        (c.top_start, [start, above]),
        (c.bottom_start, [start, below]),
        (c.top_end, [end, above]),
        (c.bottom_end, [end, below]),
    ]
    .map(|(radius, outside)| CornerShape { radius, outside });
    let edges = [x0, y0, x1, y1];
    // Smaller boxes have pixels that two opposite edges go through.
    let is_apart = |corner: &CornerShape| {
        let [across, down] = corner.center();
        corner.radius <= MAX_RADIUS && across <= x1 - x0 - 1.0 && down <= y1 - y0 - 1.0
    };
    if edges.iter().all(|edge| edge.abs() < MAX_EDGE) && shapes.iter().all(is_apart) {
        let corners = corners.find(shapes);
        draw_with_corners(shape, edges.map(|edge| edge as i64), clip, corners, target);
    } else {
        draw_any_box(shape, &rect, clip, target);
    }
}

/// Fills a box that covers these pixels, at least in part.
fn draw_with_corners(
    shape: &RoundBox,
    [x0, y0, x1, y1]: [i64; 4],
    [left, top, right, bottom]: [i64; 4],
    [top_start, bottom_start, top_end, bottom_end]: [&Corner; 4],
    target: &mut Target<'_>,
) {
    let color = pack(shape.color);
    let columns = x0.max(left)..x1.min(right);
    let rows = y0.max(top)..y1.min(bottom);
    if columns.is_empty() || rows.is_empty() {
        return;
    }
    // Places in a row of `columns`.
    let place = |x: i64| (x.clamp(columns.start, columns.end) - columns.start) as usize;
    let places = |range: Range<i64>| place(range.start)..place(range.end.max(range.start));
    let faded = |share: u32| blend(0, color, share);
    let draw_pixel = |pixels: &mut [u32], x: i64, color: u32| {
        if columns.contains(&x) {
            let under = &mut pixels[(x - columns.start) as usize];
            *under = over(*under, color);
        }
    };

    // Between the corners all rows are the same: one colour, and less of it
    // where an edge goes through the first or the last pixel.
    let above = top_start.rows.len().max(top_end.rows.len()) as i64;
    let below = bottom_start.rows.len().max(bottom_end.rows.len()) as i64;
    let first = (y0 + above).clamp(rows.start, rows.end);
    let between = first..(y1 - below).clamp(first, rows.end);
    let edge = |corner: &Corner| {
        let share = corner.shares_in(&corner.straight).first();
        share.map(|&share| faded(share))
    };
    let (start_edge, end_edge) = (edge(top_start), edge(top_end));
    let inside = x0 + i64::from(start_edge.is_some())..x1 - i64::from(end_edge.is_some());
    let inside = places(inside);
    for y in between.clone() {
        let pixels = target.row(y, &columns);
        fill_row(&mut pixels[inside.clone()], color);
        if let Some(color) = start_edge {
            draw_pixel(pixels, x0, color);
        }
        if let Some(color) = end_edge {
            draw_pixel(pixels, x1 - 1, color);
        }
    }

    for y in (rows.start..between.start).chain(between.end..rows.end) {
        let pixels = target.row(y, &columns);
        let (start, start_shares) = side_in_row(top_start, bottom_start, y - y0, y1 - 1 - y);
        let (end, end_shares) = side_in_row(top_end, bottom_end, y - y0, y1 - 1 - y);
        let mut first = x0 + start.skip;
        for &share in start_shares {
            draw_pixel(pixels, first, faded(share));
            first += 1;
        }
        let mut last = x1 - end.skip;
        for &share in end_shares {
            last -= 1;
            draw_pixel(pixels, last, faded(share));
        }
        fill_row(&mut pixels[places(first..last)], faded(start.solid));
    }
}

/// One side of a box in a row this far from its top and its bottom, and the
/// shares of its pixels.
fn side_in_row<'a>(
    above: &'a Corner,
    below: &'a Corner,
    from_top: i64,
    from_bottom: i64,
) -> (&'a CornerRow, &'a [u32]) {
    let (corner, row) = match (above.row(from_top), below.row(from_bottom)) {
        (Some(row), _) => (above, row),
        (None, Some(row)) => (below, row),
        (None, None) => (above, &above.straight),
    };
    (row, corner.shares_in(row))
}

/// Fills a box of any size, computing each row anew.
pub fn draw_any_box(
    shape: &RoundBox,
    rect: &Rect,
    [left, top, right, bottom]: [i64; 4],
    target: &mut Target<'_>,
) {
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
        let (start, end) = (start.on_row(middle, rect), end.on_row(middle, rect));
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
            *under = over(*under, faded(color, row.share(x, rect)));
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

fn to_256(share: f32) -> u32 {
    (share * 256.0 + 0.5) as u32
}

fn faded(color: u32, share: f32) -> u32 {
    blend(0, color, to_256(share))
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
