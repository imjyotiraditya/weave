//! What is on screen, kept per node.
//!
//! A node's drawing is recorded only when the node itself changes. It is then
//! compared with the old one, and only the area where they differ is repainted.
//! Where the drawing ends up on screen (scroll, translation, clip and opacity)
//! is applied when a frame is collected, so moving or fading a whole group
//! redraws nothing. Whatever is out of view is skipped together with everything
//! inside it. Nothing here touches the GPU.

mod difference;
mod painter;
mod part;

use self::painter::NodePainter;
use self::part::{Placement, glyph_rect};
use super::batch::Batches;
use super::image::Images;
use super::paint::Recorder;
use super::region::Region;
use crate::color::{Color, Premultiplied};
use crate::geometry::{Point, Rect, Size};
use crate::text;
use crate::theme::Theme;
use crate::tree::{NodeId, Tree};

pub(crate) use self::part::{Drawing, Painted, Part, TextRun};

pub(crate) struct Scene {
    pub images: Images,
    keeps_boxes: bool,
    recorder: Recorder,
    viewport: Rect,
    scale: f32,
    background: Premultiplied,
}

impl Scene {
    /// `keeps_boxes` leaves filled rectangles as they are for the backend.
    pub fn new(images: Images, keeps_boxes: bool) -> Self {
        Self {
            images,
            keeps_boxes,
            recorder: Recorder::new(1.0, keeps_boxes),
            viewport: Rect::ZERO,
            scale: 1.0,
            background: Premultiplied::TRANSPARENT,
        }
    }

    pub fn resize(&mut self, viewport: Size, scale: f32) {
        self.viewport = Rect::from_origin_size(Point::ZERO, viewport);
        self.scale = scale;
        self.recorder = Recorder::new(scale, self.keeps_boxes);
    }

    pub fn viewport(&self) -> Rect {
        self.viewport
    }

    pub fn background(&self) -> Premultiplied {
        self.background
    }

    /// Redraws the nodes that changed and returns the area to repaint.
    pub fn update(&mut self, tree: &mut Tree, theme: &Theme, background: Color) -> Region {
        let background = background.into();
        if background != self.background {
            self.background = background;
            tree.damage.add(self.viewport);
        }
        if let Some(root) = tree.root {
            let top = Placement {
                offset: Point::ZERO,
                clip: self.viewport,
                opacity: 1.0,
            };
            let mut visit = |all: bool| {
                let mut painter = NodePainter {
                    images: &mut self.images,
                    recorder: &mut self.recorder,
                    theme,
                    scale: self.scale,
                    all,
                };
                painter.visit(tree, root, top);
            };
            visit(false);
            // Without the glyphs of the frames before there usually is room.
            if text::make_room() {
                visit(true);
            }
        }
        if self.images.wants_cleaning() {
            let used = tree.nodes.values().filter_map(|n| n.painted.as_ref());
            self.images
                .free_unused(used.flat_map(|p| p.parts().iter().filter_map(Part::texture)));
        }
        std::mem::take(&mut tree.damage)
    }

    /// Collects what covers `area`, starting with the background.
    pub fn draw(&self, tree: &Tree, area: Rect, batches: &mut Batches) {
        batches.clear(area);
        if let Some(root) = tree.root {
            self.collect(tree, root, area, batches);
        }
    }

    fn collect(&self, tree: &Tree, id: NodeId, area: Rect, batches: &mut Batches) {
        let node = &tree.nodes[id];
        let Some(painted) = &node.painted else {
            return;
        };
        let placement = &painted.placement;
        if !placement
            .on_screen(node.bounds, self.scale)
            .intersects(&area)
        {
            return;
        }
        if painted.visible.intersects(&area)
            && let Some(clip) = placement.clip.intersection(&area)
        {
            for part in painted.parts() {
                if part.visible.intersects(&area) {
                    let (offset, opacity) = (part.offset, placement.opacity);
                    if opacity >= 1.0 && placement.clip.covers(&area) && part.hides(&area) {
                        batches.cover();
                    }
                    match &part.drawing {
                        Drawing::Mesh(mesh) => batches.push(clip, mesh, offset, opacity),
                        Drawing::Box(shape) => batches.push_box(clip, shape, offset, opacity),
                        Drawing::Text(run) => {
                            let color = run.color.faded(opacity);
                            // Glyphs outside of the area are not worth a pixel.
                            let wanted = area.translate(Point::ZERO - offset).scale(self.scale);
                            let glyphs = run.glyphs.iter();
                            let glyphs = glyphs.filter(|g| glyph_rect(g).intersects(&wanted));
                            batches.push_text(clip, glyphs, color, offset, self.scale);
                        }
                    }
                }
            }
        }
        for &child in &node.children {
            self.collect(tree, child, area, batches);
        }
    }
}
