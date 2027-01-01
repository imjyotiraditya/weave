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
use super::mesh::{ATLAS, TextureId, Upload};
use super::paint::Recorder;
use super::region::Region;
use crate::color::{Color, Premultiplied};
use crate::geometry::{Point, Rect, Size};
use crate::text;
use crate::theme::Theme;
use crate::tree::{NodeId, Tree};

pub(crate) use self::part::{Drawing, Painted, Part, Plain, TextRun};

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

    /// The textures to create or to change, for glyphs and for images.
    pub fn take_uploads(&mut self) -> impl Iterator<Item = (TextureId, Upload)> + use<> {
        let glyphs = text::take_upload().map(|upload| (ATLAS, upload));
        glyphs.into_iter().chain(self.images.take_pending())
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
        tree.update_bounds();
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

    /// Collects what covers `area`, which was cleared or painted over.
    pub fn draw(&self, tree: &Tree, area: Rect, batches: &mut Batches) {
        if let Some(root) = tree.root {
            self.collect(tree, root, area, batches);
        }
    }

    fn collect(&self, tree: &Tree, id: NodeId, area: Rect, batches: &mut Batches) {
        let node = &tree.nodes[id];
        let Some(painted) = &node.painted else {
            return;
        };
        if !painted.reach.intersects(&area) {
            return;
        }
        let placement = &painted.placement;
        if painted.visible.intersects(&area)
            && let Some(clip) = placement.clip.intersection(&area)
        {
            for part in painted.parts() {
                if part.visible.intersects(&area) {
                    let (offset, opacity) = (part.offset, placement.opacity);
                    if opacity >= 1.0 && placement.clip.covers(&area) && part.hides(&area) {
                        batches.cover();
                    }
                    batches.marks.push(part.visible);
                    match &part.drawing {
                        Drawing::Mesh(mesh) => match part.plain_on_screen(self.scale) {
                            Some(Plain { rect, color }) => {
                                batches.push_plain(clip, rect, color.faded(opacity));
                            }
                            None => batches.push(clip, mesh, offset, opacity),
                        },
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

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;
    use crate::graphics::paint::PaintContext;
    use crate::reactive::{Signal, signal};
    use crate::tree::layout::layout;
    use crate::tree::{invalidate_all, with_tree};
    use crate::view;
    use crate::views::View;
    use crate::views::{Canvas, Column, Stack};

    const VIEWPORT: Size = Size::new(400.0, 400.0);

    fn frame(scene: &mut Scene) -> Region {
        with_tree(|t| {
            let theme = Theme::default();
            layout(t, VIEWPORT, &theme);
            scene.update(t, &theme, Color::WHITE)
        })
    }

    fn scene(root: NodeId) -> Scene {
        with_tree(|t| t.root = Some(root));
        let mut scene = Scene::new(Images::new(1024), false);
        scene.resize(VIEWPORT, 1.0);
        frame(&mut scene);
        scene
    }

    #[test]
    fn far_apart_changes_leave_the_middle_alone() {
        let on = signal(false);
        let color = move || if on.get() { Color::WHITE } else { Color::BLACK };
        let root = view! {
            Column {
                Stack(size: 40, background: color)
                Stack(size: 300, background: Color::BLACK)
                Column(padding_start: 340) {
                    Stack(size: 40, background: color)
                }
            }
        };
        let mut scene = scene(root.node());
        assert!(frame(&mut scene).is_empty(), "nothing changed");
        on.set(true);
        let damage = frame(&mut scene);
        assert_eq!(damage.rects().len(), 2, "{damage:?}");
    }

    #[test]
    fn redrawing_the_same_thing_repaints_nothing() {
        let root = view! {
            Column {
                Stack(size: 40, background: Color::BLACK)
            }
        };
        let mut scene = scene(root.node());
        invalidate_all();
        assert!(frame(&mut scene).is_empty());
    }

    #[test]
    fn a_removed_node_is_painted_over() {
        let child = view! { Stack(size: 40, background: Color::BLACK) }.node();
        let root = view! { Column { (child) } };
        let mut scene = scene(root.node());
        with_tree(|t| t.remove(child));
        let damage = frame(&mut scene);
        assert_eq!(damage.rects().len(), 1);
        assert!(damage.rects()[0].width() >= 40.0);
    }

    #[test]
    fn opacity_reaches_descendants() {
        let shown = signal(1.0_f32);
        let child = view! { Stack(size: 40, background: Color::BLACK) }.node();
        let root = view! {
            Column(opacity: shown) {
                Column(opacity: 0.5) { (child) }
            }
        };
        let mut scene = scene(root.node());
        let opacity = || {
            with_tree(|t| {
                let painted = t.nodes[child].painted.as_ref();
                painted.map(|p| p.placement.opacity)
            })
        };
        assert_eq!(opacity(), Some(0.5));
        shown.set(0.0);
        assert!(!frame(&mut scene).is_empty());
        assert_eq!(opacity(), None);
    }

    /// A canvas that counts how often it is drawn, and draws `value`.
    fn counted(value: Signal<f32>, count: Rc<Cell<u32>>) -> impl View {
        let draw = move |cx: &mut PaintContext<'_>, &width: &f32| {
            count.set(count.get() + 1);
            let bounds = cx.bounds();
            cx.fill_rect(
                Rect::new(bounds.x(), bounds.y(), width, 10.0),
                0.0,
                Color::BLACK,
            );
        };
        view! { Canvas(value, draw, size: 50) }
    }

    #[test]
    fn moving_or_fading_a_group_draws_nothing_again() {
        let count = Rc::new(Cell::new(0));
        let at = signal(Point::ZERO);
        let shown = signal(1.0_f32);
        let root = view! {
            Stack(size: 400) {
                Stack(translate: at, opacity: shown) {
                    (counted(signal(20.0), count.clone()))
                }
            }
        };
        let mut scene = scene(root.node());
        assert_eq!(count.get(), 1);
        at.set(Point::new(0.0, 100.0));
        shown.set(0.5);
        let damage = frame(&mut scene);
        assert_eq!(count.get(), 1);
        let reaches = |y: f32| {
            damage
                .rects()
                .iter()
                .any(|r| r.contains(Point::new(5.0, y)))
        };
        assert!(reaches(5.0) && reaches(105.0), "{damage:?}");
    }

    #[test]
    fn a_box_on_whole_pixels_has_no_smooth_edges() {
        let at = signal(Point::ZERO);
        let root = view! {
            Stack(size: 400) {
                Stack(translate: at, width: 200, height: 1, background: Color::BLACK)
            }
        };
        let mut scene = scene(root.node());
        let corners = |scene: &Scene| {
            let mut batches = Batches::default();
            with_tree(|t| scene.draw(t, scene.viewport(), &mut batches));
            batches.vertices.len()
        };
        assert_eq!(corners(&scene), 4);
        at.set(Point::new(0.0, 0.5));
        frame(&mut scene);
        assert!(corners(&scene) > 4);
    }

    #[test]
    fn hidden_views_wait_until_they_show() {
        let count = Rc::new(Cell::new(0));
        let shown = signal(0.0_f32);
        let width = signal(20.0);
        let root = view! {
            Stack(size: 400) {
                Stack(opacity: shown) {
                    (counted(width, count.clone()))
                }
            }
        };
        let mut scene = scene(root.node());
        width.set(30.0);
        assert!(frame(&mut scene).is_empty());
        assert_eq!(count.get(), 0);
        shown.set(1.0);
        assert!(frame(&mut scene).rects()[0].width() >= 30.0);
        assert_eq!(count.get(), 1);
        shown.set(0.0);
        frame(&mut scene);
        width.set(40.0);
        frame(&mut scene);
        shown.set(1.0);
        assert!(frame(&mut scene).rects()[0].width() >= 40.0);
        assert_eq!(count.get(), 2);
    }
}
