//! What a node looks like, and where on screen.

use crate::color::Premultiplied;
use crate::geometry::{Point, Rect};
use crate::graphics::batch::RoundBox;
use crate::graphics::mesh::{Mesh, TextureId};
use crate::text::GlyphBox;
use crate::tree::Node;

/// Where and how strongly a node's drawing appears.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub offset: Point,
    pub clip: Rect,
    pub opacity: f32,
}

impl Placement {
    /// The placement of `node` inside a parent that passes on `self`.
    pub fn of(&self, node: &Node) -> Self {
        Self {
            offset: self.offset + node.style.translate,
            clip: self.clip,
            opacity: self.opacity * node.style.opacity,
        }
    }

    /// What `node`, placed at `self`, passes on to its children.
    pub fn inside(&self, node: &Node, scale: f32) -> Self {
        let clip = if node.style.clip || node.style.scroll {
            let rect = node.rect.translate(self.offset);
            rect.intersection(&self.clip).unwrap_or_default()
        } else {
            self.clip
        };
        Self {
            offset: self.offset - snap(node.scroll, scale),
            clip,
            opacity: self.opacity,
        }
    }

    /// Whether anything inside `area` can be seen.
    pub fn shows(&self, area: Rect, scale: f32) -> bool {
        self.opacity > 0.0 && self.on_screen(area, scale).intersects(&self.clip)
    }

    /// Where `area` ends up, with room for smooth edges and snapped text.
    pub fn on_screen(&self, area: Rect, scale: f32) -> Rect {
        area.outset((1.0 / scale).max(1.0)).translate(self.offset)
    }
}

/// The nearest whole physical pixel.
pub fn snap(p: Point, scale: f32) -> Point {
    let round = |v: f32| (v * scale).round() / scale;
    Point::new(round(p.x), round(p.y))
}

#[derive(Debug)]
pub enum Drawing {
    Mesh(Mesh),
    Box(RoundBox),
    Text(TextRun),
}

/// Glyphs on whole physical pixels.
#[derive(Debug)]
pub struct TextRun {
    pub glyphs: Vec<GlyphBox>,
    pub color: Premultiplied,
}

/// A rectangle filled with one colour.
#[derive(Clone, Copy, Debug)]
pub struct Plain {
    pub rect: Rect,
    pub color: Premultiplied,
}

/// The drawing of one shape, where the node was laid out and at full opacity.
#[derive(Debug)]
pub struct Part {
    pub drawing: Drawing,
    /// Where it hides everything below, if anywhere.
    pub solid: Option<Rect>,
    /// What the drawing looks like while its edges are between pixels, where
    /// they need not be smooth.
    pub plain: Option<Plain>,
    bounds: Rect,
    pub offset: Point,
    /// The area covered on screen.
    pub visible: Rect,
}

impl Part {
    pub fn new(drawing: Drawing, scale: f32) -> Self {
        let bounds = match &drawing {
            Drawing::Mesh(mesh) => mesh.bounds(),
            Drawing::Box(shape) => shape.rect,
            Drawing::Text(run) => {
                let boxes = run.glyphs.iter().map(glyph_rect);
                let around = boxes.fold(Rect::ZERO, |all, rect| all.union(&rect));
                around.scale(1.0 / scale)
            }
        };
        Self {
            bounds,
            drawing,
            solid: None,
            plain: None,
            offset: Point::ZERO,
            visible: Rect::ZERO,
        }
    }

    pub fn texture(&self) -> Option<TextureId> {
        match &self.drawing {
            Drawing::Mesh(mesh) => Some(mesh.texture),
            Drawing::Box(_) | Drawing::Text(_) => None,
        }
    }

    /// Whether nothing below it shows in `area`.
    pub fn hides(&self, area: &Rect) -> bool {
        self.solid
            .is_some_and(|solid| solid.translate(self.offset).covers(area))
    }

    /// The plain rectangle it looks like where it is now, if it does.
    pub fn plain_on_screen(&self, scale: f32) -> Option<Plain> {
        /// In pixels, too little to change a colour.
        const TOLERANCE: f32 = 1.0 / 512.0;
        let Plain { rect, color } = self.plain?;
        let rect = rect.translate(self.offset);
        let edges = [rect.x(), rect.y(), rect.right(), rect.bottom()];
        let is_whole = |v: f32| (v - v.round()).abs() <= TOLERANCE;
        edges
            .iter()
            .all(|v| is_whole(v * scale))
            .then_some(Plain { rect, color })
    }

    pub fn place(&mut self, at: &Placement, scale: f32) {
        // Text stays on whole pixels, or it would blur while it moves.
        self.offset = match self.drawing {
            Drawing::Text(_) => snap(at.offset, scale),
            Drawing::Mesh(_) | Drawing::Box(_) => at.offset,
        };
        let plain = self.plain_on_screen(scale).map(|plain| plain.rect);
        let bounds = plain.unwrap_or_else(|| self.bounds.translate(self.offset));
        self.visible = bounds.intersection(&at.clip).unwrap_or_default();
    }
}

/// In physical pixels.
pub fn glyph_rect(glyph: &GlyphBox) -> Rect {
    let ([x, y], [width, height]) = (glyph.at, glyph.size);
    Rect::new(x as f32, y as f32, width.into(), height.into())
}

/// What one node draws, shape by shape. Nodes have it while they or anything
/// inside them can be seen.
#[derive(Debug)]
pub struct Painted {
    pub placement: Placement,
    /// Absent while the node itself is out of view.
    pub parts: Option<Vec<Part>>,
    /// The area all parts cover on screen.
    pub visible: Rect,
    /// The same with everything inside the node, which may reach out of it.
    pub reach: Rect,
}

impl Painted {
    pub fn new(mut parts: Option<Vec<Part>>, placement: Placement, scale: f32) -> Self {
        let mut visible = Rect::ZERO;
        for part in parts.iter_mut().flatten() {
            part.place(&placement, scale);
            visible = visible.union(&part.visible);
        }
        Self {
            placement,
            parts,
            visible,
            reach: visible,
        }
    }

    pub fn parts(&self) -> &[Part] {
        self.parts.as_deref().unwrap_or_default()
    }
}
