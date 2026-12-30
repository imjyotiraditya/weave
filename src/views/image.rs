//! Raster images.

use crate::color::Color;
use crate::geometry::{Rect, Size};
use crate::graphics::image::ImageSource;
use crate::graphics::paint::PaintContext;
use crate::theme::Theme;
use crate::tree::element::Element;
use crate::tree::style::Style;
use crate::tree::{Invalidate, Tree, assign, bind_element};
use crate::views::{IntoProp, node_widget};

/// Draws an image, either stretched to the node's bounds or, as a glyph,
/// at a fixed height with its aspect ratio kept and centred.
pub(crate) struct ImageElement {
    source: ImageSource,
    /// Glyph height. Zero draws the image at its own size or stretched.
    pub glyph_size: f32,
    pub tint: Option<Color>,
    /// Glyphs default to the theme's muted text colour; pictures to none.
    glyph: bool,
}

impl ImageElement {
    pub fn picture(source: ImageSource) -> Self {
        Self {
            source,
            glyph_size: 0.0,
            tint: None,
            glyph: false,
        }
    }

    pub fn glyph(source: ImageSource, size: f32) -> Self {
        Self {
            source,
            glyph_size: size,
            tint: None,
            glyph: true,
        }
    }

    /// The largest rectangle with the image's aspect ratio centred in `bounds`.
    fn fitted(&self, bounds: Rect) -> Rect {
        let natural = self.source.size();
        if natural.width <= 0.0 || natural.height <= 0.0 {
            return bounds;
        }
        let k = (bounds.width() / natural.width).min(bounds.height() / natural.height);
        let (w, h) = (natural.width * k, natural.height * k);
        let c = bounds.center();
        Rect::new(c.x - w / 2.0, c.y - h / 2.0, w, h)
    }
}

impl Element for ImageElement {
    fn measure(&mut self, _: &Theme, _: Size) -> Size {
        let natural = self.source.size();
        if self.glyph_size > 0.0 && natural.height > 0.0 {
            let width = (self.glyph_size * natural.width / natural.height).round();
            Size::new(width, self.glyph_size)
        } else {
            natural
        }
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let tint = self
            .tint
            .or_else(|| self.glyph.then(|| cx.theme().colors.text_muted));
        let bounds = cx.bounds();
        let rect = if self.glyph {
            self.fitted(bounds)
        } else {
            bounds
        };
        let corners = cx.corners();
        cx.draw_image(&self.source, rect, corners, tint);
    }
}

node_widget!(
    /// A picture scaled to its bounds. Set `width` and `height`; without them
    /// it takes the image's own size. Round it with `corners`.
    Image
);

impl Image {
    /// A picture at its own size, unless it is given another.
    pub fn new(source: impl Into<ImageSource>) -> Self {
        let element = ImageElement::picture(source.into());
        Self {
            node: Tree::create(Box::new(element), Style::default()),
        }
    }

    /// Draws every opaque pixel in `color`.
    pub fn tint(self, color: impl IntoProp<Color>) -> Self {
        bind_element(
            self.node,
            color.into_prop(),
            Invalidate::Paint,
            |e: &mut ImageElement, v| assign(&mut e.tint, Some(v)),
        );
        self
    }
}
