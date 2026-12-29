//! The pixels inside a convex shape.

use std::ops::Range;

use super::{CENTRE, POINT, Spot};

/// The rows of a convex shape and the pixels in each whose centres are inside.
/// Shapes with a common edge share no pixel. `rows` is only a place to work.
pub fn cover<'a>(
    outline: &[Spot],
    [left, top, right, bottom]: [i64; 4],
    rows: &'a mut Vec<Range<i64>>,
) -> impl ExactSizeIterator<Item = (i64, Range<i64>)> + use<'a> {
    // The first row whose centre is not above `y`.
    let row_at = |y: i64| (y + CENTRE - 1) >> POINT;
    let [mut low, mut high] = [[i64::MAX; 2], [i64::MIN; 2]];
    for corner in outline {
        low = [low[0].min(corner[0]), low[1].min(corner[1])];
        high = [high[0].max(corner[0]), high[1].max(corner[1])];
    }
    let first = row_at(low[1]).max(top);
    let end = row_at(high[1]).min(bottom);
    // Smooth edges are full of triangles between the centres of two pixels.
    let misses = low[0] >> POINT == high[0] >> POINT
        && (low[0] & 255 > CENTRE || high[0] & 255 < CENTRE)
        || low[0] >= right << POINT
        || high[0] <= left << POINT;
    rows.clear();
    if !misses {
        rows.resize((end - first).max(0) as usize, left..right);
    }
    let count = if rows.is_empty() { 0 } else { outline.len() };
    let mut before = outline.last().copied().unwrap_or_default();
    // On which side the inside is depends on the way the outline goes around.
    let mut twice_area = 0;
    for &corner in &outline[..count] {
        twice_area += before[0] * corner[1] - before[1] * corner[0];
        before = corner;
    }
    for &corner in &outline[..count] {
        let (p, q) = if twice_area > 0 {
            (before, corner)
        } else {
            (corner, before)
        };
        before = corner;
        let from = row_at(p[1].min(q[1])).max(first);
        let to = row_at(p[1].max(q[1])).min(end);
        if from < to {
            let rows = &mut rows[(from - first) as usize..(to - first) as usize];
            Edge::new(p, q, from).limit(rows);
        }
    }
    let rows = rows.iter_mut().enumerate();
    rows.map(move |(i, row)| {
        row.end = row.end.max(row.start);
        (first + i as i64, row.clone())
    })
}

/// Which pixels of a row are on the inner side of an edge. Dividing is slow, so
/// it is done once per edge and not in every row.
struct Edge {
    /// How far inside the first pixel of the first row is, in parts of a pixel.
    inside: i64,
    /// What each row adds to it.
    more: i64,
    /// The parts in a pixel.
    pixel: i64,
    /// Whether the pixels before the edge are inside, or those after it.
    before: bool,
}

impl Edge {
    /// The edge from `p` to `q`, which is not level, from the row `top` on.
    fn new(p: Spot, q: Spot, top: i64) -> Self {
        let [dx, dy] = [q[0] - p[0], q[1] - p[1]];
        // A centre on an edge belongs to the shape on one side of it.
        let least = i64::from((dy, dx) <= (0, 0));
        let y = (top << POINT) + CENTRE;
        Self {
            inside: dx * (y - p[1]) - dy * (CENTRE - p[0]) - least,
            more: dx << POINT,
            pixel: dy.abs() << POINT,
            before: dy > 0,
        }
    }

    /// Leaves out what is on the outer side.
    fn limit(&self, rows: &mut [Range<i64>]) {
        let limit = |row: &mut Range<i64>, pixels: i64| {
            if self.before {
                row.end = row.end.min(pixels + 1);
            } else {
                row.start = row.start.max(-pixels);
            }
        };
        let Some((first, rows)) = rows.split_first_mut() else {
            return;
        };
        let mut pixels = self.inside.div_euclid(self.pixel);
        limit(first, pixels);
        if rows.is_empty() {
            return;
        }
        let mut rest = self.inside.rem_euclid(self.pixel);
        let more_pixels = self.more.div_euclid(self.pixel);
        let more_rest = self.more.rem_euclid(self.pixel);
        for row in rows {
            pixels += more_pixels;
            rest += more_rest;
            if rest >= self.pixel {
                rest -= self.pixel;
                pixels += 1;
            }
            limit(row, pixels);
        }
    }
}
