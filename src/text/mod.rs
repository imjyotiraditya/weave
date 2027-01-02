//! Fonts, and text laid out in them.

mod atlas;
mod direction;
pub(crate) mod editor;
mod face;
mod fonts;
mod layout;
mod outline;

use std::borrow::Cow;

use self::face::Face;
use self::fonts::FONTS;
use crate::error::{Error, ErrorKind};

#[cfg(any(feature = "gpu", feature = "testing", test))]
pub(crate) use self::fonts::reset_atlas;
pub(crate) use self::fonts::{
    GlyphBox, RoundCorner, make_room, place_glyphs, round_corner, set_scale, take_upload,
};
pub(crate) use self::layout::{Stop, TextLayout, layout_editable, layout_text};

/// A font weight on the usual 100 to 900 scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FontWeight(pub u16);

impl FontWeight {
    /// Thin strokes, 300.
    pub const LIGHT: Self = Self(300);
    /// Text as usual, 400.
    pub const REGULAR: Self = Self(400);
    /// Slightly stronger than usual, 500.
    pub const MEDIUM: Self = Self(500);
    /// Between medium and bold, 600.
    pub const SEMI_BOLD: Self = Self(600);
    /// Strong, 700.
    pub const BOLD: Self = Self(700);
}

impl Default for FontWeight {
    fn default() -> Self {
        Self::REGULAR
    }
}

/// A registered face at a size, to draw text with on a
/// [`Canvas`](crate::Canvas).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Font {
    /// The place of the face; absent if none is registered.
    face: Option<usize>,
    size: f32,
    /// The font's own height if not set.
    line_height: Option<f32>,
    tracking: f32,
}

impl Font {
    /// The registered face closest to `family` and `weight`.
    pub fn new(family: &str, weight: FontWeight, size: f32) -> Self {
        Self {
            face: FONTS.with_borrow(|fonts| fonts.closest(family, weight)),
            size,
            line_height: None,
            tracking: 0.0,
        }
    }

    /// The distance between lines, in logical pixels.
    pub fn line_height(self, height: f32) -> Self {
        let line_height = Some(height.max(1.0));
        Self {
            line_height,
            ..self
        }
    }

    /// Extra space between letters, in logical pixels; negative tightens.
    pub fn tracking(self, tracking: f32) -> Self {
        Self { tracking, ..self }
    }
}

/// Registers a font face under `family` at `weight`.
///
/// Text asks for a family and weight; the closest registered weight of that
/// family is used, then the closest weight of any family. Characters a face
/// lacks are taken from the other registered faces. A face stays registered
/// until the program ends.
pub fn register_font(
    family: &str,
    weight: FontWeight,
    data: impl Into<Cow<'static, [u8]>>,
) -> Result<(), Error> {
    let data = match data.into() {
        Cow::Borrowed(data) => data,
        Cow::Owned(data) => data.leak(),
    };
    let face = Face::new(family, weight, data).map_err(|e| Error::new(ErrorKind::Font, e))?;
    FONTS.with_borrow_mut(|fonts| fonts.faces.push(face));
    crate::tree::invalidate_all();
    Ok(())
}
