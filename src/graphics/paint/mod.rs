//! Drawing operations for elements.

mod recorder;

pub(crate) use self::recorder::Recorder;
use super::image::{ImageSource, Images};
use super::mesh::{ATLAS, Fill, Mesh, Vertex, atlas_uv, image_uv};
use super::shape::{Ring, add_box, add_line, add_polygon, filled, outlined};
use crate::color::Color;
use crate::geometry::{Corners, Point, Rect, Size};
use crate::text::{self, Font, TextLayout, layout_text};
use crate::theme::Theme;
use crate::tree::style::Align;

/// Where a text is relative to a point: the point is at its start, centre or
/// end on each axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anchor {
    /// Which part of the text the point is at, from left to right.
    pub x: Align,
    /// Which part of the text the point is at, from top to bottom.
    pub y: Align,
}

impl Anchor {
    /// The point is in the middle of the text.
    pub const CENTER: Self = Self::new(Align::Center, Align::Center);
    /// The point is left of the text, half way up.
    pub const START: Self = Self::new(Align::Start, Align::Center);
    /// The point is right of the text, half way up.
    pub const END: Self = Self::new(Align::End, Align::Center);

    /// An anchor for these parts of the text.
    pub const fn new(x: Align, y: Align) -> Self {
        Self { x, y }
    }
}

/// Drawing operations available to an [`Element`](crate::Element).
///
/// What is drawn is kept until the node changes. Positions are in logical
/// pixels from the window's top-left corner, before scrolling. Draw inside
/// [`bounds`](Self::bounds): a node scrolled out of view is skipped by its
/// rectangle.
pub struct PaintContext<'a> {
    pub(crate) recorder: &'a mut Recorder,
    pub(crate) images: &'a mut Images,
    pub(crate) theme: &'a Theme,
    pub(crate) scale: f32,
    pub(crate) bounds: Rect,
    pub(crate) corners: Corners,
    pub(crate) pressed: bool,
    pub(crate) hovered: bool,
}

impl PaintContext<'_> {
    /// The node's content box: its rectangle less padding.
    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The node's corner radii.
    pub fn corners(&self) -> Corners {
        self.corners
    }

    /// Whether a pointer is held down on the node.
    pub fn is_pressed(&self) -> bool {
        self.pressed
    }

    /// Whether the mouse is over the node.
    pub fn is_hovered(&self) -> bool {
        self.hovered
    }

    /// Opacity of the highlight for the node's interaction state, from the
    /// theme; zero when idle. For elements that draw their own highlight.
    pub fn highlight_opacity(&self) -> f32 {
        let k = &self.theme.components.interaction;
        if self.pressed {
            k.press_opacity
        } else if self.hovered {
            k.hover_opacity
        } else {
            0.0
        }
    }

    /// The theme in use.
    pub fn theme(&self) -> &Theme {
        self.theme
    }

    /// The nearest whole pixel.
    fn snap(&self, v: f32) -> f32 {
        (v * self.scale).round() / self.scale
    }

    /// Fills a rectangle, moved to whole pixels.
    pub fn fill_rect(&mut self, rect: Rect, corners: impl Into<Corners>, color: Color) {
        let rect = self.whole_pixels(rect);
        self.recorder.fill_box(rect, corners.into(), color);
    }

    fn whole_pixels(&self, rect: Rect) -> Rect {
        let (x, y) = (self.snap(rect.x()), self.snap(rect.y()));
        let (right, bottom) = (self.snap(rect.right()), self.snap(rect.bottom()));
        Rect::new(x, y, right - x, bottom - y)
    }

    /// Draws a line inside the edge of `rect`, moved to whole pixels.
    pub fn stroke_rect(
        &mut self,
        rect: Rect,
        corners: impl Into<Corners>,
        width: f32,
        color: Color,
    ) {
        let rect = self.whole_pixels(rect);
        if !rect.is_empty() && width > 0.0 && !color.is_transparent() {
            let rings = outlined(width, 1.0 / self.scale);
            self.recorder.box_mesh(rect, corners.into(), &rings, color);
        }
    }

    /// Fills a circle.
    pub fn fill_circle(&mut self, center: Point, radius: f32, color: Color) {
        let side = 2.0 * radius;
        let around = Rect::from_center(center, Size::new(side, side));
        self.recorder.fill_box(around, radius.into(), color);
    }

    /// Draws a line through `points`, with square ends and pointed corners.
    pub fn line(&mut self, points: &[Point], width: f32, color: Color) {
        let feather = 1.0 / self.scale;
        if width > 0.0 && !color.is_transparent() {
            self.recorder.mesh(ATLAS, |mesh| {
                add_line(mesh, points, width, feather, Fill::solid(color));
            });
        }
    }

    /// Fills a convex polygon with one colour per corner and smooth edges.
    pub fn polygon(&mut self, corners: &[(Point, Color)]) {
        self.polygons([corners]);
    }

    /// Fills many convex polygons at once, which costs less than one by one.
    pub fn polygons<P: AsRef<[(Point, Color)]>>(&mut self, polygons: impl IntoIterator<Item = P>) {
        let feather = 1.0 / self.scale;
        self.recorder.mesh(ATLAS, |mesh| {
            for polygon in polygons {
                let corners = polygon.as_ref();
                let corner = |i: usize| {
                    let (pos, color) = corners[i];
                    let fill = Fill::solid(color);
                    let (uv, color) = (fill.uv(pos), fill.color);
                    Vertex { pos, uv, color }
                };
                add_polygon(mesh, corners.len(), corner, feather);
            }
        });
    }

    /// Draws triangles, which `draw` adds to an empty mesh.
    pub fn mesh(&mut self, draw: impl FnOnce(&mut Mesh)) {
        self.recorder.mesh(ATLAS, draw);
    }

    /// Fills a convex polygon with part of an image. Each corner is a point
    /// and its place in the image, from 0 to 1 on both axes. Beyond that the
    /// pixels at the edge go on.
    pub fn image_polygon(
        &mut self,
        source: &ImageSource,
        corners: &[(Point, Point)],
        opacity: f32,
    ) {
        let size = source.size();
        let texture = self.images.texture(source, size, self.scale, false);
        let Some(texture) = texture else {
            return;
        };
        let color = Color::WHITE.with_opacity(opacity).into();
        let corner = |i: usize| {
            let (pos, at) = corners[i];
            let uv = image_uv(at.x, at.y);
            Vertex { pos, uv, color }
        };
        let feather = 1.0 / self.scale;
        self.recorder.mesh(texture.id, |mesh| {
            add_polygon(mesh, corners.len(), corner, feather);
        });
    }

    /// Draws text and returns the rectangle it takes up, whose `anchor` point
    /// is at `at`. Vertically the capital letters are placed, not the line, so
    /// centred text looks centred in any font.
    pub fn text(
        &mut self,
        at: Point,
        anchor: Anchor,
        text: &str,
        font: &Font,
        color: Color,
    ) -> Rect {
        let layout = layout_text(text, font, f32::INFINITY, None);
        let (width, capitals) = (layout.size.width, &layout.capitals);
        let left = match anchor.x {
            Align::Start | Align::Stretch => 0.0,
            Align::Center => width / 2.0,
            Align::End => width,
        };
        let top = match anchor.y {
            Align::Start | Align::Stretch => capitals.start,
            Align::Center => (capitals.start + capitals.end) / 2.0,
            Align::End => capitals.end,
        };
        let origin = at - Point::new(left, top);
        self.recorder.text(&layout, origin, color);
        Rect::from_origin_size(origin, layout.size)
    }

    /// The size [`text`](Self::text) would take up.
    pub fn measure_text(&self, text: &str, font: &Font) -> Size {
        layout_text(text, font, f32::INFINITY, None).size
    }

    /// Draws text whose top left corner is at `corner`, moved to a whole pixel,
    /// and turned around it by `angle` in radians, clockwise.
    pub fn turned_text(
        &mut self,
        corner: Point,
        angle: f32,
        text: &str,
        font: &Font,
        color: Color,
    ) {
        let layout = layout_text(text, font, f32::INFINITY, None);
        let (along, scale) = (Point::new(angle.cos(), angle.sin()), self.scale);
        let corner = Point::new(self.snap(corner.x), self.snap(corner.y));
        self.recorder.mesh(ATLAS, |mesh| {
            text::place_glyphs(&layout, |glyph| {
                let [left, top] = glyph.at.map(|v| v as f32 / scale);
                let [width, height] = glyph.size;
                let first = mesh.vertices.len() as u32;
                for (x, y) in [(0, 0), (width, 0), (width, height), (0, height)] {
                    let across = along * (left + f32::from(x) / scale);
                    let down = along.turned() * (top + f32::from(y) / scale);
                    mesh.push(Vertex {
                        pos: corner + across + down,
                        uv: atlas_uv(glyph.uv[0] + x, glyph.uv[1] + y),
                        color: color.into(),
                    });
                }
                mesh.fan(first, 4);
            });
        });
    }

    /// Draws `source` scaled to `rect`, optionally with every opaque pixel in
    /// `tint`. The rectangle is moved to whole pixels to keep the image sharp.
    pub fn draw_image(
        &mut self,
        source: &ImageSource,
        rect: Rect,
        corners: impl Into<Corners>,
        tint: Option<Color>,
    ) {
        let side = |v: f32| self.snap(v).max(1.0 / self.scale);
        let size = Size::new(side(rect.width()), side(rect.height()));
        let origin = Point::new(self.snap(rect.x()), self.snap(rect.y()));
        let rect = Rect::from_origin_size(origin, size);
        let texture = self
            .images
            .texture(source, size, self.scale, tint.is_some());
        if let Some(texture) = texture {
            let (corners, scale) = (corners.into(), self.scale);
            let fill = Fill::stretched(rect, tint.unwrap_or(Color::WHITE));
            let whole = [Ring {
                inset: 0.0,
                opacity: 1.0,
            }];
            let soft = filled(1.0 / scale);
            // Its sides are on whole pixels and need no smooth edge.
            let rings = if corners.is_zero() { &whole[..] } else { &soft };
            self.recorder.mesh(texture.id, |mesh| {
                add_box(mesh, rect, corners, rings, scale, fill);
            });
            if texture.opaque && tint.is_none_or(|tint| tint.a == 255) {
                self.recorder.mark_solid(rect, corners);
            }
        }
    }

    pub(crate) fn draw_text(&mut self, layout: &TextLayout, origin: Point, color: Color) {
        self.recorder.text(layout, origin, color);
    }

    /// Draws the shadow of a shape `elevation` pixels above its surface: a
    /// tight key shadow below it and a wider, softer ambient one around it.
    pub(crate) fn shadow(&mut self, rect: Rect, corners: Corners, elevation: f32) {
        let color = self.theme.colors.shadow;
        let layers = [
            // (offset y, blur, spread, opacity)
            (1.0, elevation.min(2.0) + 1.0, 0.0, 0.22),
            (
                elevation.max(1.0),
                elevation * 2.0 + 2.0,
                elevation.min(4.0),
                0.12,
            ),
        ];
        for (dy, blur, spread, alpha) in layers {
            let shape = rect.outset(spread).translate(Point::new(0.0, dy));
            let radius = (corners.top_start + spread).max(blur);
            let rings = filled(blur * 2.0);
            let color = color.with_opacity(alpha);
            self.recorder.box_mesh(shape, radius.into(), &rings, color);
        }
    }
}
