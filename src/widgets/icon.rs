//! Monochrome icons.

use crate::color::Color;
use crate::graphics::image::ImageSource;
use crate::tree::style::Style;
use crate::tree::{Invalidate, Tree, assign, bind_element};
use crate::views::ImageElement;
use crate::views::{IntoProp, node_widget};

/// Default icon height in logical pixels.
const DEFAULT_SIZE: f32 = 24.0;

node_widget!(
    /// A monochrome image drawn in a single colour, `icon_size` pixels tall
    /// with its aspect ratio kept. Any image with transparency works; only
    /// its alpha channel is used.
    Icon
);

impl Icon {
    /// An icon from a picture, of which only the opacity counts.
    pub fn new(source: impl Into<ImageSource>) -> Self {
        let element = ImageElement::glyph(source.into(), DEFAULT_SIZE);
        Self {
            node: Tree::create(Box::new(element), Style::default()),
        }
    }

    /// The icon colour. Defaults to the theme's muted text colour.
    pub fn tint(self, color: impl IntoProp<Color>) -> Self {
        bind_element(
            self.node,
            color.into_prop(),
            Invalidate::Paint,
            |e: &mut ImageElement, v| assign(&mut e.tint, Some(v)),
        );
        self
    }

    /// The icon height in logical pixels.
    pub fn icon_size(self, size: impl IntoProp<f32>) -> Self {
        bind_element(
            self.node,
            size.into_prop(),
            Invalidate::Layout,
            |e: &mut ImageElement, v| assign(&mut e.glyph_size, v),
        );
        self
    }
}
