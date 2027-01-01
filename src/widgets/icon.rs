//! Monochrome icons.

use crate::color::Color;
use crate::graphics::image::ImageSource;
use crate::tree::{Tree, assign};
use crate::views::{ImageElement, element_props, node_widget};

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
        Self {
            node: Tree::leaf(ImageElement::glyph(source.into(), DEFAULT_SIZE)),
        }
    }
}

element_props! {
    Icon, ImageElement {
        /// The icon colour. Defaults to the theme's muted text colour.
        pub tint: Color => Paint, |e, v| assign(&mut e.tint, Some(v));
        /// The icon height in logical pixels.
        pub icon_size: f32 => Layout, |e, v| assign(&mut e.glyph_size, v);
    }
}
