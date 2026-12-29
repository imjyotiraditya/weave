//! Pixels that triangles and glyphs are drawn from.

use super::color::{blend, pack};
use super::triangles::{HALF, SHARE};
use crate::graphics::mesh::{ATLAS_STEPS, FAR_SIDE, Pixels, Upload};

pub struct Texture {
    pub size: [usize; 2],
    pub texels: Texels,
    /// Whether nothing shows through it anywhere.
    pub opaque: bool,
    is_atlas: bool,
}

pub enum Texels {
    /// White, more or less opaque.
    Mask(Vec<u8>),
    /// `0xAARRGGBB`, multiplied by the alpha.
    Color(Vec<u32>),
}

impl Texture {
    pub fn new(upload: &Upload, is_atlas: bool) -> Self {
        let texels = Texels::new(&upload.pixels);
        Self {
            size: upload.size.map(|side| side as usize),
            opaque: matches!(&texels, Texels::Color(c) if c.iter().all(|c| c >> 24 == 255)),
            texels,
            is_atlas,
        }
    }

    /// Replaces the part with its top left corner `at`.
    pub fn replace(&mut self, at: [u32; 2], upload: &Upload) {
        let (width, wide) = (self.size[0], upload.size[0]);
        match (&mut self.texels, &Texels::new(&upload.pixels)) {
            (Texels::Mask(rows), Texels::Mask(part)) => copy_part(rows, width, at, part, wide),
            (Texels::Color(rows), Texels::Color(part)) => copy_part(rows, width, at, part, wide),
            _ => log::error!("a texture was updated in another format"),
        }
    }

    /// A texture position of a vertex in pixels.
    pub fn place(&self, uv: [i16; 2], axis: usize) -> f32 {
        let at = f32::from(uv[axis]);
        if self.is_atlas {
            at / f32::from(ATLAS_STEPS)
        } else {
            at * self.size[axis] as f32 / f32::from(FAR_SIDE)
        }
    }

    /// The colour of a pixel, or of the nearest one inside.
    pub fn pixel(&self, x: usize, y: usize) -> u32 {
        let [width, height] = self.size;
        let at = y.min(height - 1) * width + x.min(width - 1);
        match &self.texels {
            Texels::Mask(mask) => u32::from(mask[at]) * 0x0101_0101,
            Texels::Color(color) => color[at],
        }
    }

    /// The colour at a position in pixels, blended from the nearest four.
    pub fn sample(&self, u: i64, v: i64) -> u32 {
        let ((x, along), (y, down)) = (split(u), split(v));
        let pixel = |x: i64, y: i64| self.pixel(x.max(0) as usize, y.max(0) as usize);
        let row = |y: i64| match along {
            0 => pixel(x, y),
            _ => blend(pixel(x, y), pixel(x + 1, y), along),
        };
        match down {
            0 => row(y),
            _ => blend(row(y), row(y + 1), down),
        }
    }

    /// The `count` colours from a position on, if nothing has to be blended.
    pub fn row(&self, u: i64, v: i64, count: usize) -> Option<&[u32]> {
        let (Texels::Color(pixels), (x, 0), (y, 0)) = (&self.texels, split(u), split(v)) else {
            return None;
        };
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        let start = y * self.size[0] + x;
        (x + count <= self.size[0]).then(|| pixels.get(start..start + count))?
    }
}

impl Texels {
    fn new(pixels: &Pixels) -> Self {
        match pixels {
            Pixels::Mask(mask) => Self::Mask(mask.clone()),
            Pixels::Color(color) => Self::Color(color.iter().copied().map(pack).collect()),
        }
    }
}

/// Replaces part of the rows of a texture.
fn copy_part<T: Copy>(rows: &mut [T], width: usize, [left, top]: [u32; 2], part: &[T], wide: u32) {
    for (y, row) in part.chunks_exact(wide as usize).enumerate() {
        let start = (top as usize + y) * width + left as usize;
        rows[start..start + row.len()].copy_from_slice(row);
    }
}

/// The pixel before a position, counted by their centres, and the share of the
/// next one, in 256 steps.
fn split(at: i64) -> (i64, u32) {
    const DROP: i64 = SHARE - 8;
    let at = (at - HALF + (1 << (DROP - 1))) >> DROP;
    (at >> 8, (at & 255) as u32)
}
