//! Triangles with colours and a texture.
//!
//! Positions are rounded to 1/256 of a pixel and everything after that is
//! computed in whole numbers, relative to the triangle. So triangles that share
//! an edge never share or miss a pixel.

mod cover;
mod fan;
mod shade;

use std::ops::Range;

use self::cover::cover;
use self::shade::{Plane, Shade, Slope};
use super::Target;
use super::color::{RGB, fill_row, image_row, multiply, over, pack};
use super::texture::Texture;
use crate::geometry::Point;
use crate::graphics::batch::{Batches, Draw};
use crate::graphics::mesh::Vertex;

pub use self::fan::is_convex;

/// Fractional bits of a position.
const POINT: i64 = 8;
const CENTRE: i64 = 1 << (POINT - 1);
/// Fractional bits of a colour or texture position between two corners.
pub const SHARE: i64 = 16;
pub const HALF: i64 = 1 << (SHARE - 1);

/// A position in 1/256 of a pixel.
type Spot = [i64; 2];

/// Its memory is kept from frame to frame.
#[derive(Default)]
pub struct Triangles {
    /// Where the vertices of a call are.
    spots: Vec<Spot>,
    fan: Vec<u16>,
    outline: Vec<Spot>,
    rows: Vec<Range<i64>>,
}

impl Triangles {
    pub fn draw(
        &mut self,
        batches: &Batches,
        draw: &Draw,
        texture: &Texture,
        target: &mut Target<'_>,
    ) {
        let mut brush = Brush {
            texture,
            clip: target.clip(draw.clip),
            rows: &mut self.rows,
        };
        let indices = &batches.indices[draw.indices.clone()];
        let (Some(&low), Some(&high)) = (indices.iter().min(), indices.iter().max()) else {
            return;
        };
        let vertices = &batches.vertices[draw.base..];
        let spots = &mut self.spots;
        spots.clear();
        let used = &vertices[low.into()..=high.into()];
        spots.extend(used.iter().map(|v| spot(v.pos, target.scale)));
        let place = |&i: &u16| spots[usize::from(i - low)];
        let (mut triangles, _) = indices.as_chunks::<3>();
        while let Some((first, rest)) = triangles.split_first() {
            triangles = rest;
            let spots = first.each_ref().map(place);
            let corners = first.map(|i| vertices[usize::from(i)]);
            // Smooth edges are strips of two triangles. What belongs together
            // depends on the mesh alone, for the same pixels in any clip.
            if let Some((next, after)) = rest.split_first()
                && has_shades(&corners)
                && let Some((around, fourth)) = fan::join(*first, *next)
            {
                triangles = after;
                let outline = around.each_ref().map(place);
                if brush.is_outside(&outline) {
                    continue;
                }
                let fourth = (vertices[usize::from(fourth)], place(&fourth));
                if is_even(&corners, &spots, fourth) && is_convex(&outline) {
                    brush.blend(&corners, &spots, &outline, target);
                    continue;
                }
                for triangle in [first, next] {
                    let corners = triangle.map(|i| vertices[usize::from(i)]);
                    let spots = triangle.each_ref().map(place);
                    brush.blend(&corners, &spots, &spots, target);
                }
                continue;
            }
            // Most are, where a large mesh changed in a few places.
            if brush.is_outside(&spots) {
                continue;
            }
            let Some(color) = brush.solid(&corners) else {
                brush.blend(&corners, &spots, &spots, target);
                continue;
            };
            // Convex shapes come as a fan of triangles, often very thin ones.
            let same = |i: u16| vertices[usize::from(i)].color == corners[0].color;
            let count = fan::collect(*first, rest, same, &mut self.fan);
            self.outline.clear();
            self.outline.extend(self.fan.iter().map(place));
            triangles = &rest[count..];
            if count > 0 && is_convex(&self.outline) {
                brush.fill(&self.outline, color, target);
            } else {
                for triangle in std::iter::once(first).chain(&rest[..count]) {
                    brush.fill(&triangle.each_ref().map(place), color, target);
                }
            }
        }
    }
}

/// `f64::round`, which is a slow call on processors without an instruction
/// for it.
fn nearest(v: f64) -> i64 {
    (v + 0.5_f64.copysign(v)) as i64
}

pub fn spot(at: Point, scale: f32) -> Spot {
    // Far outside any window, and small enough to multiply.
    const FAR: f32 = 1.0e5;
    let place = |v: f32| nearest(((v * scale).clamp(-FAR, FAR) * (1 << POINT) as f32).into());
    [place(at.x), place(at.y)]
}

/// Twice the area of a triangle; negative if it goes around the other way.
fn area([a, b, c]: [Spot; 3]) -> i64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn has_shades([a, b, c]: &[Vertex; 3]) -> bool {
    a.color != b.color || b.color != c.color
}

/// Whether the colours of a triangle without a texture go on evenly to a fourth
/// vertex.
fn is_even(corners: &[Vertex; 3], spots: &[Spot; 3], (vertex, at): (Vertex, Spot)) -> bool {
    /// Levels of 255 that nobody sees, as positions are rounded.
    const UNSEEN: f32 = 2.0;
    let [a, b, c] = corners;
    let whole = area(*spots);
    if whole == 0 || corners.iter().any(|corner| corner.uv != vertex.uv) {
        return false;
    }
    let [p, q, r] = *spots;
    let to_b = area([p, at, r]) as f32 / whole as f32;
    let to_c = area([p, q, at]) as f32 / whole as f32;
    (0..4).all(|i| {
        let [a, b, c, d] = [a, b, c, &vertex].map(|v| f32::from(v.color.0[i]));
        (a + (b - a) * to_b + (c - a) * to_c - d).abs() <= UNSEEN
    })
}

/// What the triangles of one call are drawn with.
struct Brush<'a> {
    texture: &'a Texture,
    clip: [i64; 4],
    rows: &'a mut Vec<Range<i64>>,
}

impl Brush<'_> {
    /// Whether a shape is on the outer side of one side of the clip.
    fn is_outside(&self, spots: &[Spot]) -> bool {
        let [left, top, right, bottom] = self.clip.map(|side| side << POINT);
        let all = |is_out: &dyn Fn(&Spot) -> bool| spots.iter().all(is_out);
        all(&|s| s[1] <= top)
            || all(&|s| s[1] >= bottom)
            || all(&|s| s[0] <= left)
            || all(&|s| s[0] >= right)
    }

    /// The texture's colour if all corners are at the same point of it, as in
    /// shapes that have none.
    fn texel(&self, [a, b, c]: &[Vertex; 3]) -> Option<u32> {
        let place = |i: usize| self.texture.place(a.uv, i) as usize;
        (a.uv == b.uv && b.uv == c.uv).then(|| self.texture.pixel(place(0), place(1)))
    }

    /// The colour of a triangle that has only one.
    fn solid(&self, corners: &[Vertex; 3]) -> Option<u32> {
        let texel = self.texel(corners)?;
        (!has_shades(corners)).then(|| multiply(pack(corners[0].color), texel))
    }

    /// Fills a convex shape with one colour.
    fn fill(&mut self, outline: &[Spot], color: u32, target: &mut Target<'_>) {
        if color != 0 {
            let rows = cover(outline, self.clip, self.rows);
            for (y, row) in rows.filter(|(_, row)| !row.is_empty()) {
                fill_row(target.row(y, &row), color);
            }
        }
    }

    /// Draws a convex shape whose colour differs from pixel to pixel, as it
    /// does in the triangle with these `corners` at `spots`.
    fn blend(
        &mut self,
        corners: &[Vertex; 3],
        spots: &[Spot; 3],
        outline: &[Spot],
        target: &mut Target<'_>,
    ) {
        if area(*spots) == 0 {
            return;
        }
        let texel = self.texel(corners);
        let rows = cover(outline, self.clip, self.rows);
        if rows.len() == 0 {
            return;
        }
        let plane = Plane::new(spots);
        let shade = Shade::new(corners, &plane);
        // Steep edges have many rows without a pixel.
        let rows = rows.filter(|(_, row)| !row.is_empty());
        if let Some(texel) = texel {
            return draw_shades(rows, &shade, texel, target);
        }
        let texture = self.texture;
        let places = [0, 1].map(|i| {
            let places = corners.each_ref().map(|v| texture.place(v.uv, i));
            plane.slope(places)
        });
        draw_image(rows, texture, places, &shade, target);
    }
}

/// Pixels whose colours are computed at once.
const AT_ONCE: usize = 64;

/// Draws rows of pixels in the colours of `shade`, each multiplied by `texel`.
fn draw_shades(
    rows: impl Iterator<Item = (i64, Range<i64>)>,
    shade: &Shade,
    texel: u32,
    target: &mut Target<'_>,
) {
    if shade.is_level() {
        for (y, row) in rows {
            let color = multiply(shade.at(row.start, y), texel);
            fill_row(target.row(y, &row), color);
        }
        return;
    }
    let mut colors = [0; AT_ONCE];
    for (y, row) in rows {
        let pixels = target.row(y, &row);
        // Most rows of a smooth edge are a pixel or two.
        if pixels.len() < 8 {
            for (under, x) in pixels.iter_mut().zip(row) {
                *under = over(*under, multiply(shade.at(x, y), texel));
            }
            continue;
        }
        for (part, x) in pixels.chunks_mut(AT_ONCE).zip(row.step_by(AT_ONCE)) {
            let colors = &mut colors[..part.len()];
            shade.colors(x, y, colors);
            image_row(part, colors, texel);
        }
    }
}

/// Draws rows of pixels from the places `[u, v]` of a texture, each multiplied
/// by the colour of `shade`.
fn draw_image(
    rows: impl Iterator<Item = (i64, Range<i64>)>,
    texture: &Texture,
    [u, v]: [Slope; 2],
    shade: &Shade,
    target: &mut Target<'_>,
) {
    // Most images are drawn at their own size.
    let straight = u.along_x == 1 << SHARE && v.along_x == 0;
    let mut colors = [0; AT_ONCE];
    for (y, row) in rows {
        let pixels = target.row(y, &row);
        let texels = straight
            .then(|| texture.row(u.at(row.start, y), v.at(row.start, y), pixels.len()))
            .flatten();
        match (texels, shade) {
            (Some(texels), Shade::One(u32::MAX)) if texture.opaque => {
                for (under, texel) in pixels.iter_mut().zip(texels) {
                    *under = texel & RGB;
                }
            }
            (Some(texels), Shade::One(color)) => image_row(pixels, texels, *color),
            (Some(texels), _) => {
                for ((under, &texel), x) in pixels.iter_mut().zip(texels).zip(row) {
                    if texel != 0 {
                        *under = over(*under, multiply(shade.at(x, y), texel));
                    }
                }
            }
            // One on its way somewhere is between two pixels.
            (None, Shade::One(color)) if straight => {
                for (part, x) in pixels.chunks_mut(AT_ONCE).zip(row.step_by(AT_ONCE)) {
                    let colors = &mut colors[..part.len()];
                    texture.sample_row(u.at(x, y), v.at(x, y), colors);
                    image_row(part, colors, *color);
                }
            }
            (None, _) => {
                for (under, x) in pixels.iter_mut().zip(row) {
                    let texel = texture.sample(u.at(x, y), v.at(x, y));
                    *under = over(*under, multiply(shade.at(x, y), texel));
                }
            }
        }
    }
}
