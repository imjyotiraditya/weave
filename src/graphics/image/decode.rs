//! Reading images.

use std::borrow::Cow;
use std::io::Cursor;

use super::{ImageSource, Info};
use crate::color::{Color, Premultiplied};
use crate::geometry::Size;

/// A decoded image.
pub(super) struct Bitmap {
    pub size: [u32; 2],
    pub pixels: Vec<Premultiplied>,
}

impl ImageSource {
    pub(super) fn read_info(&self) -> Info {
        #[cfg(feature = "svg")]
        if let Ok(bytes) = self.bytes()
            && let Some(svg) = svg::parse(&bytes)
        {
            let size = svg.size();
            return Info {
                size: Size::new(size.width(), size.height()),
                vector: true,
            };
        }
        let dims = match self {
            Self::File(path) => image::image_dimensions(path).ok(),
            Self::Static(bytes) => image::ImageReader::new(Cursor::new(bytes))
                .with_guessed_format()
                .ok()
                .and_then(|r| r.into_dimensions().ok()),
        };
        Info {
            size: dims.map_or(Size::ZERO, |(w, h)| Size::new(w as f32, h as f32)),
            vector: false,
        }
    }

    fn bytes(&self) -> Result<Cow<'static, [u8]>, String> {
        match self {
            Self::File(path) => std::fs::read(path)
                .map(Into::into)
                .map_err(|e| e.to_string()),
            Self::Static(bytes) => Ok((*bytes).into()),
        }
    }

    /// Decodes the image, at `pixels` if given.
    pub(super) fn decode(&self, pixels: Option<[u32; 2]>) -> Result<Bitmap, String> {
        let bytes = self.bytes()?;
        #[cfg(feature = "svg")]
        if self.info().vector {
            return svg::render(&bytes, pixels.ok_or("no size to draw at")?);
        }
        let rgba = image::load_from_memory(&bytes)
            .map_err(|e| e.to_string())?
            .into_rgba8();
        let color = |p: &image::Rgba<u8>| {
            let [r, g, b, a] = p.0;
            Color::rgba(r, g, b, a).into()
        };
        let image = Bitmap {
            size: [rgba.width(), rgba.height()],
            pixels: rgba.pixels().map(color).collect(),
        };
        Ok(match pixels {
            Some(pixels) => shrink(image, pixels),
            None => image,
        })
    }
}

/// Resamples premultiplied pixels, so transparent ones do not bleed colour.
fn shrink(image: Bitmap, [w, h]: [u32; 2]) -> Bitmap {
    let [width, height] = image.size;
    let buffer = image::RgbaImage::from_fn(width, height, |x, y| {
        image::Rgba(image.pixels[(y * width + x) as usize].0)
    });
    let small = image::imageops::resize(&buffer, w, h, image::imageops::FilterType::CatmullRom);
    Bitmap {
        size: [w, h],
        pixels: small.pixels().map(|p| Premultiplied(p.0)).collect(),
    }
}

#[cfg(feature = "svg")]
mod svg {
    use resvg::{tiny_skia, usvg};

    use super::{Bitmap, Premultiplied};

    pub fn parse(bytes: &[u8]) -> Option<usvg::Tree> {
        let start = bytes.trim_ascii_start();
        (start.starts_with(b"<svg") || start.starts_with(b"<?xml"))
            .then(|| usvg::Tree::from_data(bytes, &usvg::Options::default()).ok())
            .flatten()
    }

    pub fn render(bytes: &[u8], [w, h]: [u32; 2]) -> Result<Bitmap, String> {
        let tree = parse(bytes).ok_or("not a valid SVG")?;
        let mut pixmap = tiny_skia::Pixmap::new(w, h).ok_or("empty size")?;
        let size = tree.size();
        let fit =
            tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
        resvg::render(&tree, fit, &mut pixmap.as_mut());
        let pixels = pixmap.data().as_chunks().0.iter().copied();
        Ok(Bitmap {
            size: [w, h],
            pixels: pixels.map(Premultiplied).collect(),
        })
    }
}
