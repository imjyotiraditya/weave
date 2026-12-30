//! Filled rectangles with round corners.

use std::ops::Range;

use super::Target;
use super::color::{blend, fill_row, over, pack};
use crate::geometry::Rect;
use crate::graphics::batch::RoundBox;

/// Radii whose corners are remembered. A radius that is animated goes through
/// many.
const MAX_CORNERS: usize = 32;
/// The largest radius remembered, to bound the memory.
const MAX_RADIUS: f32 = 64.0;
/// Past this every `f32` is a whole number, even if the edge was not.
const MAX_EDGE: f32 = 8_388_608.0;

/// The corners of boxes that start and end at whole pixels, as most do. They look
/// the same in each, so they are computed once for each radius.
#[derive(Default)]
pub struct CornerCache(Vec<Corner>);

/// A corner, seen from the outermost row and column of its box.
struct Corner {
    radius: f32,
    rows: Vec<CornerRow>,
}

struct CornerRow {
    /// Pixels outside of the box.
    skip: i64,
    /// How much of the pixels after those is inside, up to 256. All others are.
    shares: Vec<u32>,
}

impl Corner {
    fn new(radius: f32) -> Self {
        let depth = radius.ceil();
        let rect = Rect::new(0.0, 0.0, 2.0 * depth, 2.0 * depth);
        let side = Side {
            at: 0.0,
            inwards: 1.0,
            above: radius,
            below: 0.0,
        };
        let row = |y: i64| {
            let row = side.on_row(y as f32 + 0.5, &rect);
            let skip = row.first.max(0.0) as i64;
            // The pixels past the middle of a circle belong to its other side.
            let shares = skip..row.solid.min(radius - 0.5).ceil() as i64;
            CornerRow {
                skip,
                shares: shares.map(|x| to_256(row.share(x as f32 + 0.5))).collect(),
            }
        };
        Self {
            radius,
            rows: (0..depth as i64).map(row).collect(),
        }
    }
}

impl CornerCache {
    /// The rows of the corners with these radii.
    fn find(&mut self, radii: [f32; 4]) -> [&Vec<CornerRow>; 4] {
        if self.0.len() + radii.len() > MAX_CORNERS {
            self.0.clear();
        }
        let found = radii.map(|radius| {
            let known = self.0.iter().position(|corner| corner.radius == radius);
            known.unwrap_or_else(|| {
                self.0.push(Corner::new(radius));
                self.0.len() - 1
            })
        });
        found.map(|at| &self.0[at].rows)
    }
}

/// Fills a box. Pixels at its outline get the share of the colour that is
/// inside them, as from the soft edges of a shape made of triangles.
pub fn draw_box(shape: &RoundBox, clip: Rect, corners: &mut CornerCache, target: &mut Target<'_>) {
    let clip = target.clip(clip);
    let rect = shape.rect.scale(target.scale);
    let edges = [rect.x(), rect.y(), rect.right(), rect.bottom()];
    let c = shape.corners.map(|radius| radius * target.scale);
    let radii = [c.top_start, c.bottom_start, c.top_end, c.bottom_end];
    let is_whole = |edge: &f32| edge.fract() == 0.0 && edge.abs() < MAX_EDGE;
    if edges.iter().all(is_whole) && radii.iter().all(|&radius| radius <= MAX_RADIUS) {
        let corners = corners.find(radii);
        draw_whole_box(shape, edges.map(|edge| edge as i64), clip, corners, target);
    } else {
        draw_any_box(shape, &rect, clip, target);
    }
}

/// Fills a box between whole pixels.
fn draw_whole_box(
    shape: &RoundBox,
    [x0, y0, x1, y1]: [i64; 4],
    [left, top, right, bottom]: [i64; 4],
    [top_start, bottom_start, top_end, bottom_end]: [&Vec<CornerRow>; 4],
    target: &mut Target<'_>,
) {
    let color = pack(shape.color);
    let above = y0 + top_start.len().max(top_end.len()) as i64;
    let below = y1 - bottom_start.len().max(bottom_end.len()) as i64;
    let columns = x0.max(left)..x1.min(right);
    if columns.is_empty() {
        return;
    }
    for y in y0.max(top)..y1.min(bottom) {
        let pixels = target.row(y, &columns);
        if (above..below).contains(&y) {
            fill_row(pixels, color);
            continue;
        }
        let from_edges = [y - y0, y1 - 1 - y];
        let mut soften = |x: i64, share: u32| {
            if columns.contains(&x) {
                let under = &mut pixels[(x - columns.start) as usize];
                *under = over(*under, blend(0, color, share));
            }
        };
        let (mut first, mut last) = (x0, x1);
        if let Some(row) = corner_row([top_start, bottom_start], from_edges) {
            first += row.skip;
            for &share in &row.shares {
                soften(first, share);
                first += 1;
            }
        }
        if let Some(row) = corner_row([top_end, bottom_end], from_edges) {
            last -= row.skip;
            for &share in &row.shares {
                last -= 1;
                soften(last, share);
            }
        }
        let solid = first.max(columns.start)..last.min(columns.end);
        if !solid.is_empty() {
            let at = |x: i64| (x - columns.start) as usize;
            fill_row(&mut pixels[at(solid.start)..at(solid.end)], color);
        }
    }
}

/// The row of the top or the bottom corner this far from both edges; none
/// between the corners.
fn corner_row(
    [above, below]: [&Vec<CornerRow>; 2],
    [from_top, from_bottom]: [i64; 2],
) -> Option<&CornerRow> {
    let row = above.get(from_top as usize);
    row.or_else(|| below.get(from_bottom as usize))
}

fn draw_any_box(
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
