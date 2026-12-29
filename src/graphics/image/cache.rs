//! The textures of images in use.

use std::collections::{HashMap, HashSet};

use super::ImageSource;
use super::decode::Bitmap;
use crate::geometry::Size;
use crate::graphics::mesh::{ATLAS, Pixels, TextureId, Upload};

/// Most bytes of images out of view kept for when they show again: about eight
/// screens of 1280x768 pixels.
const BUDGET: usize = 32 << 20;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    source: ImageSource,
    /// Size drawn at, in physical pixels; `None` for the image's own size.
    pixels: Option<[u32; 2]>,
    /// White wherever the image is opaque, to be coloured when drawn.
    mask: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct ImageTexture {
    pub id: TextureId,
    /// Whether nothing shows through it anywhere.
    pub opaque: bool,
    bytes: usize,
}

/// Textures of the images drawn so far, and those still to be uploaded.
///
/// An image is drawn from a texture with exactly the pixels it covers, so it
/// is neither blurred nor jagged. Only a raster image drawn larger than it is
/// gets stretched by the GPU.
pub(crate) struct Images {
    /// `None` for images that cannot be loaded.
    textures: HashMap<Key, Option<ImageTexture>>,
    pending: Vec<(TextureId, Upload)>,
    freed: Vec<TextureId>,
    /// Bytes of all textures.
    bytes: usize,
    /// Whether textures may have become useless since the last clean-up.
    wants_cleaning: bool,
    last: TextureId,
    /// The longest side the GPU can handle.
    max_side: u32,
}

impl Images {
    pub fn new(max_side: u32) -> Self {
        Self {
            textures: HashMap::new(),
            pending: Vec::new(),
            freed: Vec::new(),
            bytes: 0,
            wants_cleaning: false,
            last: ATLAS,
            max_side,
        }
    }

    /// The texture for `source` drawn at `size` logical pixels.
    pub fn texture(
        &mut self,
        source: &ImageSource,
        size: Size,
        scale: f32,
        mask: bool,
    ) -> Option<ImageTexture> {
        let info = source.info();
        let limit = self.max_side as f32;
        let target =
            [size.width, size.height].map(|side| (side * scale).round().clamp(1.0, limit) as u32);
        let own = [info.size.width, info.size.height];
        // An image too large for the GPU is made as large as fits.
        let fit = (limit / own[0].max(own[1])).min(1.0);
        let largest = own.map(|side| (side * fit) as u32);
        let shrinks = target != largest && target[0] <= largest[0] && target[1] <= largest[1];
        let pixels = if info.vector || shrinks {
            Some(target)
        } else {
            (fit < 1.0).then_some(largest)
        };
        let key = Key {
            source: source.clone(),
            pixels,
            mask,
        };
        if let Some(texture) = self.textures.get(&key) {
            return *texture;
        }
        let texture = match source.decode(key.pixels) {
            Ok(Bitmap { size, pixels }) => {
                let opaque = pixels.iter().all(|p| p.0[3] == 255);
                let pixels = if mask {
                    Pixels::Mask(pixels.iter().map(|p| p.0[3]).collect())
                } else {
                    Pixels::Color(pixels)
                };
                let at = None;
                let upload = Upload { at, size, pixels };
                self.last.0 += 1;
                let bytes = upload.bytes();
                self.bytes += bytes;
                self.pending.push((self.last, upload));
                Some(ImageTexture {
                    id: self.last,
                    opaque,
                    bytes,
                })
            }
            Err(e) => {
                log::error!("cannot load the image {source:.80?}: {e}");
                None
            }
        };
        self.wants_cleaning |=
            self.bytes > BUDGET || self.textures.keys().any(|k| k.source == key.source);
        self.textures.insert(key, texture);
        texture
    }

    pub fn wants_cleaning(&self) -> bool {
        self.wants_cleaning
    }

    /// Frees textures that are not in `used`: other sizes of an image that is,
    /// as left behind by one that is resized, and all of them over the budget.
    /// Otherwise an image out of view stays, so showing it again is instant.
    pub fn free_unused(&mut self, used: impl Iterator<Item = TextureId>) {
        self.wants_cleaning = false;
        let used: HashSet<TextureId> = used.collect();
        let shown: HashSet<ImageSource> = self
            .textures
            .iter()
            .filter(|(_, texture)| texture.is_some_and(|t| used.contains(&t.id)))
            .map(|(key, _)| key.source.clone())
            .collect();
        let over = self.bytes > BUDGET;
        self.textures.retain(|key, texture| match *texture {
            Some(ImageTexture { id, bytes, .. })
                if !used.contains(&id) && (over || shown.contains(&key.source)) =>
            {
                self.freed.push(id);
                self.bytes -= bytes;
                false
            }
            _ => true,
        });
    }

    pub fn take_pending(&mut self) -> Vec<(TextureId, Upload)> {
        std::mem::take(&mut self.pending)
    }

    pub fn take_freed(&mut self) -> Vec<TextureId> {
        std::mem::take(&mut self.freed)
    }
}
