//! Turning glyph outlines into pixels.

use skrifa::outline::OutlinePen;
use zeno::{Command, Mask, PathBuilder};

use super::atlas::LARGEST_GLYPH;

/// An outline in pixels, with y pointing down.
#[derive(Default)]
pub struct Outline {
    path: Vec<Command>,
    shift: f32,
}

/// Opacity per pixel, with the place of its corner relative to the pen.
pub struct Bitmap {
    pub at: [i32; 2],
    pub size: [u16; 2],
    pub pixels: Vec<u8>,
}

impl Outline {
    /// Everything added is moved to the right by `shift`.
    pub fn new(shift: f32) -> Self {
        Self {
            shift,
            ..Self::default()
        }
    }

    fn place(&self, x: f32, y: f32) -> [f32; 2] {
        [x + self.shift, -y]
    }

    /// The share of each pixel that is inside. `None` if there is no area, or
    /// more than the atlas has room for.
    pub fn fill(&self) -> Option<Bitmap> {
        let mut mask = Mask::new(&self.path);
        let mut size = [0; 2];
        mask.inspect(|_, width, height| size = [width, height]);
        if size.iter().any(|&side| side > LARGEST_GLYPH) {
            log::warn!("a letter of {size:?} pixels is too large to be drawn");
            return None;
        }
        let (mut pixels, place) = mask.render();
        if pixels.is_empty() {
            return None;
        }
        for pixel in &mut pixels {
            // Blended as sRGB values, text would look too thin.
            let covered = u32::from(*pixel);
            *pixel = ((510 - covered) * covered / 255) as u8;
        }
        Some(Bitmap {
            at: [place.left, place.top],
            size: [place.width.try_into().ok()?, place.height.try_into().ok()?],
            pixels,
        })
    }
}

impl OutlinePen for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.place(x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.place(x, y));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.path.quad_to(self.place(cx, cy), self.place(x, y));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let (first, second) = (self.place(cx0, cy0), self.place(cx1, cy1));
        self.path.curve_to(first, second, self.place(x, y));
    }

    fn close(&mut self) {
        self.path.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(corners: &[[f32; 2]]) -> Bitmap {
        let mut outline = Outline::default();
        outline.move_to(corners[0][0], corners[0][1]);
        corners[1..]
            .iter()
            .for_each(|c| outline.line_to(c[0], c[1]));
        outline.close();
        outline.fill().expect("the outline has an area")
    }

    #[test]
    fn whole_pixels_are_opaque() {
        let square = draw(&[[1.0, 1.0], [4.0, 1.0], [4.0, 3.0], [1.0, 3.0]]);
        assert_eq!((square.at, square.size), ([1, -3], [3, 2]));
        assert!(square.pixels.iter().all(|&p| p == 255));
    }

    #[test]
    fn a_letter_too_large_for_the_atlas_is_left_out() {
        for side in [LARGEST_GLYPH as f32 + 1.0, 1e30] {
            let mut outline = Outline::default();
            outline.move_to(0.0, 0.0);
            outline.line_to(side, 0.0);
            outline.line_to(0.0, side);
            outline.close();
            assert!(outline.fill().is_none());
        }
    }

    #[test]
    fn a_slanted_edge_covers_pixels_in_part() {
        let triangle = draw(&[[0.0, 0.0], [8.0, 0.0], [0.0, 2.0]]);
        // The opacity as the share of the pixel it stands for.
        let share = |p: &u8| 1.0 - (1.0 - f32::from(*p) / 255.0).sqrt();
        let area: f32 = triangle.pixels.iter().map(share).sum();
        assert!((area - 8.0).abs() < 0.05, "{area}");
        let row = &triangle.pixels[..8];
        assert!(row.is_sorted_by(|a, b| a >= b), "{row:?}");
    }
}
