//! Triangles, and the textures they are filled with.

use crate::color::{Color, Premultiplied};
use crate::geometry::{Point, Rect};

/// A texture on the backend.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct TextureId(pub u32);

/// The glyph atlas, with a white corner for shapes that have no texture.
pub(crate) const ATLAS: TextureId = TextureId(0);

/// Positions in the atlas are in this part of a pixel.
pub(crate) const ATLAS_STEPS: i16 = 8;

/// The middle of the white corner.
pub(crate) const WHITE: [i16; 2] = [ATLAS_STEPS; 2];

/// Left of the white corner, which goes on there. Shaders add noise to what is
/// left of its texture, as only gradients need it.
pub(crate) const GRADIENT: [i16; 2] = [-ATLAS_STEPS, ATLAS_STEPS];

/// The far side of an image. Positions beyond it show the pixels at the edge.
pub(crate) const FAR_SIDE: i16 = 1 << 14;

#[cfg(feature = "gpu")]
impl TextureId {
    /// What takes a vertex's `uv` to 0 to 1 across a texture of this size.
    pub fn uv_scale(self, size: [u32; 2]) -> [f32; 2] {
        match self {
            ATLAS => size.map(|side| 1.0 / (side as f32 * f32::from(ATLAS_STEPS))),
            _ => [1.0 / f32::from(FAR_SIDE); 2],
        }
    }
}

pub(crate) enum Pixels {
    /// White, more or less opaque.
    Mask(Vec<u8>),
    Color(Vec<Premultiplied>),
}

/// A new texture, or a change to part of one.
pub(crate) struct Upload {
    /// The corner of the part; `None` replaces the texture.
    pub at: Option<[u32; 2]>,
    pub size: [u32; 2],
    pub pixels: Pixels,
}

impl Upload {
    pub fn bytes(&self) -> usize {
        match &self.pixels {
            Pixels::Mask(mask) => mask.len(),
            Pixels::Color(color) => size_of_val(&color[..]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable))]
#[repr(C)]
pub(crate) struct Vertex {
    pub pos: Point,
    /// In 1/`ATLAS_STEPS` pixels of the atlas; in an image `FAR_SIDE` is the
    /// far side.
    pub uv: [i16; 2],
    pub color: Premultiplied,
}

/// Triangles with one colour per corner, blended in between. Their edges are
/// hard; for a shape with smooth edges see
/// [`polygon`](crate::PaintContext::polygon).
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u32>,
    pub(crate) texture: TextureId,
}

impl Mesh {
    /// Adds a corner and returns its number.
    pub fn vertex(&mut self, at: Point, color: Color) -> u32 {
        self.push(Vertex {
            pos: at,
            uv: GRADIENT,
            color: color.into(),
        })
    }

    /// Adds a triangle between three corners. Numbers without a corner make the
    /// mesh invalid, and it is not drawn.
    pub fn triangle(&mut self, corners: [u32; 3]) {
        self.indices.extend(corners);
    }

    /// Adds a convex polygon.
    pub fn polygon(&mut self, corners: &[(Point, Color)]) {
        let first = self.vertices.len() as u32;
        for &(at, color) in corners {
            self.vertex(at, color);
        }
        self.fan(first, corners.len() as u32);
    }

    /// Fills the outline made of the `count` corners from `first` on.
    pub(crate) fn fan(&mut self, first: u32, count: u32) {
        for i in 2..count {
            self.triangle([first, first + i - 1, first + i]);
        }
    }

    /// Fills between rows of four corners each, all those from `first` on.
    pub(crate) fn fill_rows(&mut self, first: u32) {
        let last_row = (self.vertices.len() as u32).saturating_sub(4);
        for row in (first..last_row).step_by(4) {
            for a in row..row + 3 {
                self.triangle([a, a + 1, a + 5]);
                self.triangle([a, a + 5, a + 4]);
            }
        }
    }

    pub(crate) fn push(&mut self, vertex: Vertex) -> u32 {
        self.vertices.push(vertex);
        self.vertices.len() as u32 - 1
    }

    /// Empties the mesh and keeps its memory.
    pub(crate) fn reset(&mut self, texture: TextureId) {
        self.vertices.clear();
        self.indices.clear();
        self.texture = texture;
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    pub(crate) fn is_valid(&self) -> bool {
        let count = self.vertices.len() as u32;
        self.indices.iter().all(|&i| i < count)
    }

    pub(crate) fn triangles(&self) -> impl Iterator<Item = [u32; 3]> {
        self.indices.as_chunks().0.iter().copied()
    }

    pub(crate) fn bounds(&self) -> Rect {
        Rect::around(self.vertices.iter().map(|v| v.pos))
    }
}

/// How a shape is filled.
#[derive(Clone, Copy)]
pub(crate) struct Fill {
    pub color: Premultiplied,
    source: Source,
}

#[derive(Clone, Copy)]
enum Source {
    /// The same place for every corner, with no image.
    One([i16; 2]),
    /// An image stretched over a rectangle.
    Image(Rect),
}

impl Fill {
    pub fn solid(color: Color) -> Self {
        Self {
            color: color.into(),
            source: Source::One(WHITE),
        }
    }

    /// A colour that fades slowly enough to show bands.
    pub fn gradient(color: Color) -> Self {
        Self {
            color: color.into(),
            source: Source::One(GRADIENT),
        }
    }

    /// An image stretched over `rect`, multiplied by `tint`.
    pub fn stretched(rect: Rect, tint: Color) -> Self {
        Self {
            color: tint.into(),
            source: Source::Image(rect),
        }
    }

    pub fn uv(&self, at: Point) -> [i16; 2] {
        match self.source {
            Source::One(uv) => uv,
            Source::Image(rect) => {
                let at = at - rect.origin;
                image_uv(at.x / rect.width(), at.y / rect.height())
            }
        }
    }
}

/// The corner of a pixel in the atlas.
pub(crate) fn atlas_uv(x: u16, y: u16) -> [i16; 2] {
    [x, y].map(|v| v as i16 * ATLAS_STEPS)
}

/// A place in an image, from 0 to 1 on both axes.
pub(crate) fn image_uv(x: f32, y: f32) -> [i16; 2] {
    [x, y].map(|v| (v * f32::from(FAR_SIDE)).round() as i16)
}
