//! The registered faces, and what is drawn with them in the atlas.

use std::cell::RefCell;
use std::collections::HashMap;

use super::atlas::Atlas;
use super::face::Face;
use super::{FontWeight, TextLayout};
use crate::geometry::Point;
use crate::graphics::mesh::Upload;

/// A glyph as it looks at one size and place between two pixels.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    face: usize,
    glyph: u32,
    /// Bits of the size in physical pixels.
    size: u32,
    /// Quarters of a pixel to the right.
    shift: u8,
}

/// A glyph in the atlas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GlyphBox {
    /// Physical pixels from the origin of the text.
    pub at: [i32; 2],
    pub uv: [u16; 2],
    pub size: [u16; 2],
}

/// The top left corner of a round box in the atlas, with a transparent pixel
/// outside of it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RoundCorner {
    pub uv: [u16; 2],
    /// Pixels from there on that the straight sides start after.
    pub reach: u16,
}

pub struct Fonts {
    pub faces: Vec<Face>,
    atlas: Atlas,
    /// By their radius in 1/8 of a pixel.
    corners: HashMap<u16, Option<RoundCorner>>,
    /// Where each glyph is, relative to its pen position; absent for those
    /// that draw nothing.
    glyphs: HashMap<GlyphKey, Option<GlyphBox>>,
    pub shaping: Option<harfrust::Buffer>,
    pub scale: f32,
    /// Text was laid out without any font, and a warning written.
    pub missing: bool,
}

thread_local! {
    pub static FONTS: RefCell<Fonts> = RefCell::new(Fonts {
        faces: Vec::new(),
        atlas: Atlas::default(),
        corners: HashMap::new(),
        glyphs: HashMap::new(),
        shaping: None,
        scale: 1.0,
        missing: false,
    });
}

impl Fonts {
    pub fn closest(&self, family: &str, weight: FontWeight) -> Option<usize> {
        let faces = || self.faces.iter().enumerate();
        let distance = |(_, face): &(usize, &Face)| face.weight.0.abs_diff(weight.0);
        faces()
            .filter(|(_, face)| face.family == family)
            .min_by_key(distance)
            .or_else(|| faces().min_by_key(distance))
            .map(|(i, _)| i)
    }

    /// Finds a glyph in the atlas, drawing it there first if needed.
    fn glyph(&mut self, key: GlyphKey) -> Option<GlyphBox> {
        if let Some(&glyph) = self.glyphs.get(&key) {
            return glyph;
        }
        let shift = f32::from(key.shift) / 4.0;
        let size = f32::from_bits(key.size);
        let bitmap = self.faces[key.face].draw(key.glyph, size, shift);
        let glyph = bitmap.and_then(|bitmap| {
            Some(GlyphBox {
                at: bitmap.at,
                uv: self.atlas.add(bitmap.size, &bitmap.pixels)?,
                size: bitmap.size,
            })
        });
        self.glyphs.insert(key, glyph);
        glyph
    }

    fn empty_atlas(&mut self) {
        self.atlas = Atlas::default();
        self.corners.clear();
        self.glyphs.clear();
    }
}

/// Finds the corner of a box with this radius in physical pixels, drawing it
/// first if needed. Large ones are not worth the room.
pub(crate) fn round_corner(radius: f32) -> Option<RoundCorner> {
    const LARGEST: f32 = 64.0;
    if radius <= 0.0 || radius > LARGEST {
        return None;
    }
    let key = (radius * 8.0).round() as u16;
    FONTS.with_borrow_mut(|fonts| {
        if let Some(&corner) = fonts.corners.get(&key) {
            return corner;
        }
        let radius = f32::from(key) / 8.0;
        let reach = (radius + 1.5).ceil() as u16;
        // One more, as the last is blended with it.
        let side = reach + 1;
        // From the middle of the arc to the middle of a pixel.
        let away = |i: u16| (1.0 + radius - (f32::from(i) + 0.5)).max(0.0);
        let share = |x: u16, y: u16| {
            if x == 0 || y == 0 {
                return 0.0;
            }
            (radius + 0.5 - away(x).hypot(away(y))).clamp(0.0, 1.0)
        };
        let pixels = (0..side).flat_map(|y| (0..side).map(move |x| (x, y)));
        let pixels: Vec<u8> = pixels
            .map(|(x, y)| (share(x, y) * 255.0).round() as u8)
            .collect();
        let uv = fonts.atlas.add([side; 2], &pixels);
        let corner = uv.map(|uv| RoundCorner { uv, reach });
        fonts.corners.insert(key, corner);
        corner
    })
}

/// Forgets the glyph atlas, whose copy on the backend is lost.
#[cfg(any(feature = "gpu", feature = "testing", test))]
pub(crate) fn reset_atlas() {
    FONTS.with_borrow_mut(Fonts::empty_atlas);
}

/// Empties the glyph atlas if something did not fit. All text has to be drawn
/// again then, which is what it returns.
pub(crate) fn make_room() -> bool {
    FONTS.with_borrow_mut(|fonts| {
        let full = fonts.atlas.is_full();
        if full {
            fonts.empty_atlas();
        }
        full
    })
}

/// Sets the physical pixels per logical pixel that glyphs are drawn for.
pub(crate) fn set_scale(scale: f32) {
    FONTS.with_borrow_mut(|f| f.scale = scale);
}

/// Glyphs added since the last call, to pass to the backend.
pub(crate) fn take_upload() -> Option<Upload> {
    FONTS.with_borrow_mut(|f| f.atlas.take_upload())
}

/// Finds the glyphs of a text in the atlas, for drawing it at a whole pixel.
pub(crate) fn place_glyphs(layout: &TextLayout, mut add: impl FnMut(GlyphBox)) {
    FONTS.with_borrow_mut(|fonts| {
        let scale = fonts.scale;
        let size = (layout.font_size * scale).to_bits();
        for glyph in &layout.glyphs {
            let Point { x, y } = glyph.at * scale;
            let quarters = (x * 4.0).round();
            let left = (quarters / 4.0).floor();
            let key = GlyphKey {
                face: glyph.face,
                glyph: glyph.id,
                size,
                shift: (quarters - left * 4.0) as u8,
            };
            if let Some(found) = fonts.glyph(key) {
                let [dx, dy] = found.at;
                let [x, y] = Point::new(left, y).to_pixel(1.0);
                let at = [x + dx, y + dy];
                add(GlyphBox { at, ..found });
            }
        }
    });
}
