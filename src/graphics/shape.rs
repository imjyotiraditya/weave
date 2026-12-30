//! Shapes as triangles.
//!
//! An edge fades out over one pixel, centred on the outline, so it looks smooth
//! without multisampling.

use std::f32::consts::FRAC_PI_2;

use super::mesh::{ATLAS_STEPS, Fill, Mesh, Vertex, atlas_uv};
use crate::color::Premultiplied;
use crate::geometry::{Corners, Point, Rect};
use crate::text::RoundCorner;

/// How far the straight parts of a round corner may be off, in pixels.
const TOLERANCE: f32 = 0.05;

/// An outline inside a box and how opaque the box is there.
#[derive(Clone, Copy)]
pub struct Ring {
    /// Distance from the edge; negative is outside.
    pub inset: f32,
    pub opacity: f32,
}

/// The rings of a filled box whose edge fades over `feather`.
pub fn filled(feather: f32) -> [Ring; 2] {
    let half = feather / 2.0;
    [ring(-half, 0.0), ring(half, 1.0)]
}

/// The rings of a line of this width inside the edge of a box.
pub fn outlined(width: f32, feather: f32) -> [Ring; 4] {
    let half = feather / 2.0;
    // A line thinner than a pixel is as wide as one, but fainter.
    let opacity = (width / feather).min(1.0);
    let width = width.max(feather);
    [
        ring(-half, 0.0),
        ring(half, opacity),
        ring(width - half, opacity),
        ring(width + half, 0.0),
    ]
}

fn ring(inset: f32, opacity: f32) -> Ring {
    Ring { inset, opacity }
}

/// Adds the area between each ring and the next. The last one is filled unless
/// it is transparent. `scale` is the number of pixels per unit.
pub fn add_box(
    mesh: &mut Mesh,
    rect: Rect,
    corners: Corners,
    rings: &[Ring],
    scale: f32,
    fill: Fill,
) {
    let c = corners.clamp(rect.size);
    let middle = rect.center();
    let (left, top, right, bottom) = (rect.x(), rect.y(), rect.right(), rect.bottom());
    // Each corner with the direction to the inside, clockwise.
    let corners = [
        (left, top, 1.0, 1.0, c.top_start),
        (right, top, -1.0, 1.0, c.top_end),
        (right, bottom, -1.0, -1.0, c.bottom_end),
        (left, bottom, 1.0, -1.0, c.bottom_start),
    ];
    // The sides of a small box meet in the middle.
    let meet = |at: f32, middle: f32, inside: f32| {
        if inside > 0.0 {
            at.min(middle)
        } else {
            at.max(middle)
        }
    };
    let first = mesh.vertices.len() as u32;
    for (x, y, inside_x, inside_y, radius) in corners {
        let steps = steps(radius * scale);
        let (sin, cos) = (FRAC_PI_2 / steps.max(1) as f32).sin_cos();
        // From one side of the box to the next.
        let mut inwards = if inside_x == inside_y {
            Point::new(inside_x, 0.0)
        } else {
            Point::new(0.0, inside_y)
        };
        for _ in 0..=steps {
            for ring in rings {
                let arc = radius - ring.inset;
                let (dx, dy) = if steps > 0 && arc > 0.0 {
                    (
                        radius * inside_x - arc * inwards.x,
                        radius * inside_y - arc * inwards.y,
                    )
                } else {
                    (ring.inset * inside_x, ring.inset * inside_y)
                };
                let pos = Point::new(
                    meet(x + dx, middle.x, inside_x),
                    meet(y + dy, middle.y, inside_y),
                );
                mesh.push(Vertex {
                    pos,
                    uv: fill.uv(pos),
                    color: fill.color.faded(ring.opacity),
                });
            }
            inwards = inwards * cos + inwards.turned() * sin;
        }
    }
    let width = rings.len() as u32;
    let end = mesh.vertices.len() as u32;
    let mut before = end - width;
    for column in (first..end).step_by(rings.len()) {
        for ring in 1..width {
            let (a, b) = (before + ring, column + ring);
            mesh.triangle([a - 1, b - 1, b]);
            mesh.triangle([a - 1, b, a]);
        }
        before = column;
    }
    if rings.last().is_some_and(|ring| ring.opacity > 0.0) {
        let last = first + width - 1;
        for column in (last + 2 * width..end).step_by(rings.len()) {
            mesh.triangle([last, column - width, column]);
        }
    }
}

/// Adds a filled box whose edges and corners are read from the atlas, which
/// takes far fewer and larger triangles.
pub fn add_masked_box(
    mesh: &mut Mesh,
    rect: Rect,
    corner: RoundCorner,
    scale: f32,
    color: Premultiplied,
) {
    // Where the mask starts, ends, and does both again from the other side.
    let lines = |low: f32, high: f32| {
        let pixel = 1.0 / scale;
        let (from, to) = (low - pixel, high + pixel);
        let depth = (f32::from(corner.reach) * pixel).min((to - from) / 2.0);
        let inside = (depth * scale * f32::from(ATLAS_STEPS)).round() as i16;
        [
            (from, 0),
            (from + depth, inside),
            (to - depth, inside),
            (to, 0),
        ]
    };
    let [u, v] = atlas_uv(corner.uv[0], corner.uv[1]);
    let first = mesh.vertices.len() as u32;
    for (y, down) in lines(rect.y(), rect.bottom()) {
        for (x, along) in lines(rect.x(), rect.right()) {
            mesh.push(Vertex {
                pos: Point::new(x, y),
                uv: [u + along, v + down],
                color,
            });
        }
    }
    for row in 0..3 {
        for column in 0..3 {
            let a = first + row * 4 + column;
            mesh.triangle([a, a + 1, a + 5]);
            mesh.triangle([a, a + 5, a + 4]);
        }
    }
}

/// Straight parts that a quarter of a circle is made of.
fn steps(radius: f32) -> u32 {
    /// Of a larger circle no window shows more than a nearly straight part.
    const LARGEST: f32 = 1e5;
    if radius <= 0.0 {
        return 0;
    }
    let angle = 2.0 * (1.0 - TOLERANCE / radius.min(LARGEST)).max(0.0).acos();
    (FRAC_PI_2 / angle).ceil() as u32
}

/// Adds a line through `points` with square ends and pointed corners.
pub fn add_line(mesh: &mut Mesh, points: &[Point], width: f32, feather: f32, fill: Fill) {
    let mut points = points.to_vec();
    points.dedup();
    let [first_point, .., last_point] = points[..] else {
        return;
    };
    let opacity = (width / feather).min(1.0);
    let (inner, outer) = ((width - feather).max(0.0) / 2.0, width.max(feather) / 2.0);
    let outer = outer + feather / 2.0;
    let first = mesh.vertices.len() as u32;
    let mut row = |at: Point, side: Point, opacity: f32| {
        for (across, opacity) in [
            (-outer, 0.0),
            (-inner, opacity),
            (inner, opacity),
            (outer, 0.0),
        ] {
            let pos = at + side * across;
            let color = fill.color.faded(opacity);
            let uv = fill.uv(pos);
            mesh.push(Vertex { pos, uv, color });
        }
    };
    let direction = |i: usize| (points[i + 1] - points[i]).normalized();
    let (start, end) = (direction(0), direction(points.len() - 2));
    let soft = feather / 2.0;
    row(first_point - start * soft, start.turned(), 0.0);
    row(first_point + start * soft, start.turned(), opacity);
    for part in points.windows(3) {
        let [before, corner, after] = part[..] else {
            continue;
        };
        let side = |a: Point, b: Point| (b - a).normalized().turned();
        let side = side(before, corner) + side(corner, after);
        // Longer at a corner to keep the width, up to a very sharp one.
        row(corner, side * (2.0 / side.dot(side).max(0.25)), opacity);
    }
    row(last_point - end * soft, end.turned(), opacity);
    row(last_point + end * soft, end.turned(), 0.0);
    let rows = (mesh.vertices.len() as u32 - first) / 4;
    for row in 0..rows - 1 {
        for column in 0..3 {
            let a = first + row * 4 + column;
            mesh.triangle([a, a + 1, a + 5]);
            mesh.triangle([a, a + 5, a + 4]);
        }
    }
}

/// Adds a convex polygon.
pub fn add_polygon(mesh: &mut Mesh, n: usize, corner: impl Fn(usize) -> Vertex, feather: f32) {
    if n < 3 {
        return;
    }
    let area: f32 = (0..n)
        .map(|i| corner(i).pos.cross(corner((i + 1) % n).pos))
        .sum();
    let outwards = area.signum() * feather / 2.0;
    let normal = |a: Point, b: Point| (b - a).normalized().turned() * -1.0;
    let base = mesh.vertices.len() as u32;
    // Three vertices per corner: inside, and outside of the edge before and of
    // the edge after it.
    for i in 0..n {
        let (previous, next) = (corner((i + n - 1) % n).pos, corner((i + 1) % n).pos);
        let corner = corner(i);
        let before = normal(previous, corner.pos);
        let after = normal(corner.pos, next);
        let middle = (before + after) * 0.5;
        // Lengthened to keep the edges their width up to the corner.
        let miter = middle * (outwards / middle.dot(middle).max(f32::EPSILON));
        let room = (corner.pos - previous)
            .length()
            .min((next - corner.pos).length())
            / 2.0;
        let inwards = miter * (room / miter.length().max(f32::EPSILON)).min(1.0);
        // Outside, a sharp corner is cut off so that it does not grow a spike.
        let sharp = middle.dot(middle) < 0.25;
        let (first, second) = if sharp {
            (before * outwards, after * outwards)
        } else {
            (miter, miter)
        };
        mesh.push(Vertex {
            pos: corner.pos - inwards,
            ..corner
        });
        for offset in [first, second] {
            mesh.push(Vertex {
                pos: corner.pos + offset,
                color: Premultiplied::TRANSPARENT,
                ..corner
            });
        }
        if sharp {
            let inside = base + 3 * i as u32;
            mesh.triangle([inside, inside + 1, inside + 2]);
        }
    }
    for i in 1..n as u32 - 1 {
        mesh.triangle([base, base + 3 * i, base + 3 * (i + 1)]);
    }
    for i in 0..n as u32 {
        let (a, b) = (base + 3 * i, base + 3 * ((i + 1) % n as u32));
        mesh.triangle([a, a + 2, b + 1]);
        mesh.triangle([a, b + 1, b]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Color;

    #[test]
    fn edges_stay_soft_up_to_a_sharp_corner() {
        // The corner at the origin is about 6 degrees wide.
        let corners = [(0.0, 0.0), (200.0, 0.0), (200.0, 20.0)].map(|(x, y)| Vertex {
            pos: Point::new(x, y),
            uv: [1; 2],
            color: Color::WHITE.into(),
        });
        let mut mesh = Mesh::default();
        add_polygon(&mut mesh, corners.len(), |i| corners[i], 1.0);
        // Vertices beside the flat edge, at its sharp end.
        let (inside, outside) = (mesh.vertices[0].pos, mesh.vertices[2].pos);
        assert!((inside.y - 0.5).abs() < 0.01, "{inside:?}");
        assert!((outside.y + 0.5).abs() < 0.01, "{outside:?}");
        let reach = mesh.bounds();
        assert!(reach.x() > -1.0 && reach.y() > -1.0, "{reach:?}");
    }

    #[test]
    fn a_box_reaches_half_a_pixel_past_its_edge() {
        let rect = Rect::new(10.0, 20.0, 30.0, 8.0);
        for radius in [0.0, 2.0, 4.0, 90.0] {
            let mut mesh = Mesh::default();
            let white = Fill::solid(Color::WHITE);
            add_box(&mut mesh, rect, radius.into(), &filled(1.0), 1.0, white);
            let (reach, expected) = (mesh.bounds(), rect.outset(0.5));
            assert!((reach.x() - expected.x()).abs() < 0.01, "{reach:?}");
            assert!(
                (reach.bottom() - expected.bottom()).abs() < 0.01,
                "{reach:?}"
            );
            assert!(mesh.is_valid());
        }
    }

    #[test]
    fn a_line_needs_two_points() {
        let mut mesh = Mesh::default();
        let at = Point::new(5.0, 5.0);
        add_line(&mut mesh, &[at, at], 2.0, 1.0, Fill::solid(Color::WHITE));
        assert!(mesh.is_empty());
        let end = Point::new(5.0, 25.0);
        add_line(&mut mesh, &[at, end], 2.0, 1.0, Fill::solid(Color::WHITE));
        assert_eq!(mesh.bounds(), Rect::new(3.5, 4.5, 3.0, 21.0));
    }
}
