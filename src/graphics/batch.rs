//! What a frame draws: triangles in one buffer and the calls that use them.

use std::ops::Range;

use super::mesh::{ATLAS, Mesh, TextureId, Vertex, WHITE, atlas_uv};
use crate::color::Premultiplied;
use crate::geometry::{Corners, Point, Rect};
use crate::text::GlyphBox;

/// Vertices that 16-bit indices can tell apart. Every GPU supports those, and
/// they are half the size of 32-bit ones.
const MAX_VERTICES: usize = 1 << 16;
/// The triangles of a rectangle, whose corners go from left to right and then
/// from top to bottom.
const QUAD: [u16; 6] = [0, 1, 2, 2, 1, 3];

#[derive(Debug)]
pub(crate) enum Command {
    /// Replaces everything in the rectangle with the background, which cannot
    /// be seen if it is `covered`.
    Clear {
        area: Rect,
        covered: bool,
    },
    Draw(Draw),
    /// Only for a backend that draws boxes and text by itself.
    #[cfg_attr(
        not(any(feature = "software", feature = "testing")),
        expect(dead_code, reason = "a GPU gets boxes as triangles")
    )]
    Box(Rect, RoundBox),
    #[cfg_attr(
        not(any(feature = "software", feature = "testing")),
        expect(dead_code, reason = "a GPU gets text as triangles")
    )]
    Text {
        clip: Rect,
        color: Premultiplied,
        glyphs: Range<usize>,
    },
}

/// A filled rectangle with round corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RoundBox {
    pub rect: Rect,
    pub corners: Corners,
    pub color: Premultiplied,
}

/// Triangles with one texture and one clip rectangle.
#[derive(Debug)]
pub(crate) struct Draw {
    pub clip: Rect,
    pub texture: TextureId,
    /// The indices count from this vertex.
    pub base: usize,
    pub indices: Range<usize>,
}

/// The buffers are kept from frame to frame.
#[derive(Default)]
pub(crate) struct Batches {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u16>,
    pub glyphs: Vec<GlyphBox>,
    pub commands: Vec<Command>,
    /// Where anything but the background may show, in logical pixels.
    pub marks: Vec<Rect>,
    /// How much of each was there before the area being drawn.
    before: [usize; 5],
    keeps_text: bool,
}

impl Batches {
    /// `keeps_text` leaves glyphs as they are for the backend.
    pub fn new(keeps_text: bool) -> Self {
        Self {
            keeps_text,
            ..Self::default()
        }
    }

    pub fn reset(&mut self) {
        self.vertices.clear();
        self.indices.clear();
        self.glyphs.clear();
        self.commands.clear();
        self.marks.clear();
    }

    /// Starts drawing an area by clearing it.
    pub fn clear(&mut self, area: Rect) {
        let covered = false;
        self.commands.push(Command::Clear { area, covered });
        self.start();
    }

    /// Starts drawing an area that shows nothing but `color` outside of `marks`
    /// by painting those over. What is drawn next can join the same call, so
    /// this is not for a backend that draws boxes by itself.
    pub fn paint_over(&mut self, area: Rect, marks: &[Rect], color: Premultiplied, scale: f32) {
        self.start();
        for mark in marks {
            // Every pixel it touches.
            let rect = mark.scale(scale).round_out().scale(1.0 / scale);
            self.push_plain(area, rect, color);
        }
    }

    /// Remembers where the area being drawn begins.
    fn start(&mut self) {
        self.before = [
            self.vertices.len(),
            self.indices.len(),
            self.glyphs.len(),
            self.commands.len(),
            self.marks.len(),
        ];
    }

    /// Forgets what was drawn in the area so far: what comes next covers it.
    pub fn cover(&mut self) {
        let [vertices, indices, glyphs, commands, marks] = self.before;
        self.vertices.truncate(vertices);
        self.indices.truncate(indices);
        self.glyphs.truncate(glyphs);
        self.commands.truncate(commands);
        self.marks.truncate(marks);
        if let Some(Command::Clear { covered, .. }) = self.commands.last_mut() {
            *covered = true;
        }
    }

    /// Adds `mesh`, joined with the call before it where possible.
    pub fn push(&mut self, clip: Rect, mesh: &Mesh, offset: Point, opacity: f32) {
        let place = |v: &Vertex| Vertex {
            pos: v.pos + offset,
            uv: v.uv,
            color: v.color.faded(opacity),
        };
        if mesh.vertices.len() <= MAX_VERTICES {
            let sizes = [mesh.vertices.len(), mesh.indices.len()];
            let first = self.make_room(clip, mesh.texture, sizes);
            self.vertices.extend(mesh.vertices.iter().map(place));
            let indices = mesh.indices.iter();
            self.indices
                .extend(indices.map(|&i| (first + i as usize) as u16));
            return;
        }
        // Too large for one call: the triangles no longer share vertices.
        for corners in mesh.triangles() {
            let first = self.make_room(clip, mesh.texture, [3, 3]);
            self.vertices
                .extend(corners.map(|i| place(&mesh.vertices[i as usize])));
            self.indices.extend([0, 1, 2].map(|i| (first + i) as u16));
        }
    }

    /// Adds a rectangle without smooth edges.
    pub fn push_plain(&mut self, clip: Rect, rect: Rect, color: Premultiplied) {
        let (left, top, right, bottom) = (rect.x(), rect.y(), rect.right(), rect.bottom());
        let corners = [(left, top), (right, top), (left, bottom), (right, bottom)];
        let corners = corners.map(|(x, y)| Vertex {
            pos: Point::new(x, y),
            uv: WHITE,
            color,
        });
        self.push_quad(clip, corners);
    }

    /// Adds a rectangle that shows a part of the atlas.
    #[inline]
    fn push_quad(&mut self, clip: Rect, corners: [Vertex; 4]) {
        let first = self.make_room(clip, ATLAS, [4, 6]) as u16;
        self.vertices.extend(corners);
        self.indices.extend(QUAD.map(|i| first + i));
    }

    /// Adds a box, clipped to `clip`.
    pub fn push_box(&mut self, clip: Rect, shape: &RoundBox, offset: Point, opacity: f32) {
        let shape = RoundBox {
            rect: shape.rect.translate(offset),
            corners: shape.corners,
            color: shape.color.faded(opacity),
        };
        self.commands.push(Command::Box(clip, shape));
    }

    /// Adds glyphs, whose places are in physical pixels.
    pub fn push_text<'a>(
        &mut self,
        clip: Rect,
        glyphs: impl Iterator<Item = &'a GlyphBox>,
        color: Premultiplied,
        offset: Point,
        scale: f32,
    ) {
        let [left, top] = offset.to_pixel(scale);
        let glyphs = glyphs.map(|glyph| GlyphBox {
            at: [left + glyph.at[0], top + glyph.at[1]],
            ..*glyph
        });
        if self.keeps_text {
            let start = self.glyphs.len();
            self.glyphs.extend(glyphs);
            let glyphs = start..self.glyphs.len();
            self.commands.push(Command::Text {
                clip,
                color,
                glyphs,
            });
            return;
        }
        for GlyphBox { at, uv, size } in glyphs {
            let [width, height] = size;
            let corners = [(0, 0), (width, 0), (0, height), (width, height)];
            let place = |start: i32, along: u16| (start + i32::from(along)) as f32 / scale;
            let corners = corners.map(|(x, y)| Vertex {
                pos: Point::new(place(at[0], x), place(at[1], y)),
                uv: atlas_uv(uv[0] + x, uv[1] + y),
                color,
            });
            self.push_quad(clip, corners);
        }
    }

    /// Makes the last call one that can take this many more vertices and
    /// indices, and returns the index of the next vertex in it.
    fn make_room(&mut self, clip: Rect, texture: TextureId, sizes: [usize; 2]) -> usize {
        let [vertices, indices] = sizes;
        let last = self.commands.iter_mut().rev().find_map(|c| match c {
            Command::Draw(draw) => Some(draw),
            _ => None,
        });
        let next = self.vertices.len();
        let base = last
            .map(|draw| draw.base)
            .filter(|base| next - base + vertices <= MAX_VERTICES)
            .unwrap_or(next);
        match self.commands.last_mut() {
            Some(Command::Draw(draw))
                if draw.clip == clip && draw.texture == texture && draw.base == base =>
            {
                draw.indices.end += indices;
            }
            _ => {
                let start = self.indices.len();
                self.commands.push(Command::Draw(Draw {
                    clip,
                    texture,
                    base,
                    indices: start..start + indices,
                }));
            }
        }
        next - base
    }
}

/// The whole pixels of a `width` by `height` window inside `rect`, as left,
/// top, right and bottom.
pub(crate) fn pixels(rect: Rect, scale: f32, [width, height]: [u32; 2]) -> [i32; 4] {
    let edge = |v: f32, max: u32| (v * scale).round().clamp(0.0, max as f32) as i32;
    [
        edge(rect.x(), width),
        edge(rect.y(), height),
        edge(rect.right(), width),
        edge(rect.bottom(), height),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Color;

    const CLIP: Rect = Rect::new(0.0, 0.0, 100.0, 100.0);

    fn square() -> Mesh {
        let mut mesh = Mesh::default();
        let corners = [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)];
        mesh.polygon(&corners.map(|(x, y)| (Point::new(x, y), Color::WHITE)));
        mesh
    }

    fn draws(batches: &Batches) -> Vec<&Draw> {
        let draws = batches.commands.iter().filter_map(|c| match c {
            Command::Draw(draw) => Some(draw),
            _ => None,
        });
        draws.collect()
    }

    #[test]
    fn neighbours_with_the_same_clip_are_one_call() {
        let mut batches = Batches::default();
        batches.push(CLIP, &square(), Point::ZERO, 1.0);
        batches.push(CLIP, &square(), Point::new(5.0, 0.0), 1.0);
        assert_eq!(draws(&batches).len(), 1);
        assert_eq!(batches.indices[6..], [4, 5, 6, 4, 6, 7]);
        assert_eq!(batches.vertices[4].pos.x, 5.0);
        batches.push(Rect::new(0.0, 0.0, 9.0, 9.0), &square(), Point::ZERO, 1.0);
        assert_eq!(draws(&batches).len(), 2);
    }

    #[test]
    fn painting_over_is_one_call_with_what_follows() {
        let color = Premultiplied([0, 0, 0, 255]);
        let mut batches = Batches::default();
        batches.paint_over(CLIP, &[Rect::new(10.2, 10.0, 5.0, 5.0)], color, 2.0);
        batches.push(CLIP, &square(), Point::ZERO, 1.0);
        assert_eq!(draws(&batches).len(), 1);
        assert_eq!(batches.vertices[0].pos, Point::new(10.0, 10.0));
        assert_eq!(batches.vertices[3].pos, Point::new(15.5, 15.0));
        batches.cover();
        assert!(batches.vertices.is_empty() && batches.commands.is_empty());
    }

    #[test]
    fn indices_stay_small_in_a_large_frame() {
        let mut large = Mesh::default();
        for i in 0..20_000 {
            large.vertices.extend(square().vertices);
            large.fan(i * 4, 4);
        }
        let mut batches = Batches::default();
        batches.push(CLIP, &square(), Point::ZERO, 1.0);
        batches.push(CLIP, &large, Point::ZERO, 1.0);
        let draws = draws(&batches);
        assert!(draws.len() > 1);
        assert_eq!(draws.last().map(|d| d.indices.end), Some(6 + 120_000));
        for draw in draws {
            let last = batches.indices[draw.indices.clone()].iter().max();
            let last = draw.base + usize::from(*last.expect("a call draws something"));
            assert!(last < batches.vertices.len());
        }
    }
}
