//! Turning drawing operations into the parts of a node.

use crate::color::Color;
use crate::geometry::{Corners, Insets, Point, Rect};
use crate::graphics::batch::RoundBox;
use crate::graphics::mesh::{ATLAS, Fill, Mesh, TextureId};
use crate::graphics::scene::{Drawing, Part, Plain, TextRun};
use crate::graphics::shape::{Ring, add_box, add_masked_box, filled};
use crate::text::{self, GlyphBox, TextLayout};

/// Collects what one node after another draws. The memory of drawings that were
/// replaced is used for the next ones.
pub struct Recorder {
    scale: f32,
    /// Whether the backend draws boxes by itself, without triangles.
    keeps_boxes: bool,
    parts: Vec<Part>,
    meshes: Vec<Mesh>,
    glyphs: Vec<Vec<GlyphBox>>,
}

impl Recorder {
    pub fn new(scale: f32, keeps_boxes: bool) -> Self {
        Self {
            scale,
            keeps_boxes,
            parts: Vec::new(),
            meshes: Vec::new(),
            glyphs: Vec::new(),
        }
    }

    /// The parts recorded since the last call.
    pub fn finish(&mut self) -> Vec<Part> {
        std::mem::take(&mut self.parts)
    }

    pub fn reuse(&mut self, mut parts: Vec<Part>) {
        for part in parts.drain(..) {
            match part.drawing {
                Drawing::Mesh(mesh) => self.meshes.push(mesh),
                Drawing::Text(run) => self.glyphs.push(run.glyphs),
                Drawing::Box(_) => {}
            }
        }
        self.parts = parts;
    }

    pub fn mesh(&mut self, texture: TextureId, draw: impl FnOnce(&mut Mesh)) {
        let mut mesh = self.meshes.pop().unwrap_or_default();
        mesh.reset(texture);
        draw(&mut mesh);
        if mesh.is_empty() || !mesh.is_valid() {
            if !mesh.is_empty() {
                log::error!("a mesh refers to corners it does not have");
            }
            self.meshes.push(mesh);
        } else {
            self.parts.push(Part::new(Drawing::Mesh(mesh), self.scale));
        }
    }

    pub fn fill_box(&mut self, rect: Rect, corners: Corners, color: Color) {
        if rect.is_empty() || color.is_transparent() {
            return;
        }
        if self.keeps_boxes {
            let shape = RoundBox {
                rect,
                corners: corners.clamp(rect.size),
                color: color.into(),
            };
            self.parts.push(Part::new(Drawing::Box(shape), self.scale));
        } else {
            self.fill_box_mesh(rect, corners.clamp(rect.size), color);
        }
        if color.a == 255 {
            self.mark_solid(rect, corners);
        }
    }

    fn fill_box_mesh(&mut self, rect: Rect, corners: Corners, color: Color) {
        let (radius, scale) = (corners.top_start, self.scale);
        let corner = (corners == Corners::all(radius))
            .then(|| text::round_corner(radius * scale))
            .flatten();
        match corner {
            Some(corner) => self.mesh(ATLAS, |mesh| {
                add_masked_box(mesh, rect, corner, scale, color.into());
            }),
            None => self.box_mesh(rect, corners, &filled(1.0 / scale), color),
        }
        if corners.is_zero()
            && let Some(part) = self.parts.last_mut()
        {
            let color = color.into();
            part.plain = Some(Plain { rect, color });
        }
    }

    /// Notes that the last part hides what is below its box.
    pub fn mark_solid(&mut self, rect: Rect, corners: Corners) {
        let c = corners.clamp(rect.size);
        let radius = c
            .top_start
            .max(c.top_end)
            .max(c.bottom_end)
            .max(c.bottom_start);
        // The middle of a corner's arc is 0.29 radii from both sides.
        let inset = if radius > 0.0 {
            0.3 * radius + 1.0 / self.scale
        } else {
            0.0
        };
        if let Some(part) = self.parts.last_mut() {
            part.solid = Some(rect.inset(Insets::all(inset)));
        }
    }

    pub fn box_mesh(&mut self, rect: Rect, corners: Corners, rings: &[Ring], color: Color) {
        let scale = self.scale;
        self.mesh(ATLAS, |mesh| {
            add_box(mesh, rect, corners, rings, scale, Fill::solid(color));
        });
    }

    pub fn text(&mut self, layout: &TextLayout, origin: Point, color: Color) {
        let mut glyphs = self.glyphs.pop().unwrap_or_default();
        glyphs.clear();
        let [left, top] = origin.to_pixel(self.scale);
        text::place_glyphs(layout, |glyph| {
            let [x, y] = glyph.at;
            let at = [left + x, top + y];
            glyphs.push(GlyphBox { at, ..glyph });
        });
        if glyphs.is_empty() || color.is_transparent() {
            self.glyphs.push(glyphs);
        } else {
            let color = color.into();
            let run = Drawing::Text(TextRun { glyphs, color });
            self.parts.push(Part::new(run, self.scale));
        }
    }
}
