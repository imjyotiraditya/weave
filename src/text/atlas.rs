//! One texture with all glyphs in use.

use crate::graphics::mesh::{Pixels, Upload};

const WIDTH: u32 = 1024;
const FIRST_HEIGHT: u32 = 64;
/// Every GPU supports textures of this size.
const MAX_HEIGHT: u32 = 2048;
/// Space around each glyph, so that turned text does not show its neighbours.
const GAP: u32 = 1;
/// Longest side of a glyph that always fits into an empty atlas.
pub const LARGEST_GLYPH: u32 = 1000;

/// Glyphs of about the same height, side by side.
struct Shelf {
    top: u32,
    height: u32,
    used: u32,
}

/// Opacity per pixel. Its top left corner is opaque.
pub struct Atlas {
    height: u32,
    pixels: Vec<u8>,
    shelves: Vec<Shelf>,
    /// Left, top, right and bottom of what the backend does not have yet.
    changed: Option<[u32; 4]>,
    /// The backend has a texture of this size.
    created: bool,
    full: bool,
}

impl Default for Atlas {
    fn default() -> Self {
        let mut atlas = Self {
            height: FIRST_HEIGHT,
            pixels: vec![0; (WIDTH * FIRST_HEIGHT) as usize],
            shelves: Vec::new(),
            changed: None,
            created: false,
            full: false,
        };
        atlas.add([2, 2], &[255; 4]);
        atlas
    }
}

impl Atlas {
    /// Copies a glyph into the atlas and returns its corner, or `None` if
    /// there is no room.
    pub fn add(&mut self, [width, height]: [u16; 2], pixels: &[u8]) -> Option<[u16; 2]> {
        let size = [width, height].map(u32::from);
        let Some([left, top]) = self.find_room(size) else {
            self.full = true;
            return None;
        };
        for (y, row) in pixels.chunks_exact(usize::from(width)).enumerate() {
            let start = (top as usize + y) * WIDTH as usize + left as usize;
            self.pixels[start..start + row.len()].copy_from_slice(row);
        }
        let [right, bottom] = [left + size[0], top + size[1]];
        self.changed = Some(match self.changed {
            Some([l, t, r, b]) => [l.min(left), t.min(top), r.max(right), b.max(bottom)],
            None => [left, top, right, bottom],
        });
        Some([left as u16, top as u16])
    }

    fn find_room(&mut self, size: [u32; 2]) -> Option<[u32; 2]> {
        let [width, height] = size.map(|side| side + GAP);
        if width > WIDTH {
            return None;
        }
        let fits = |s: &&mut Shelf| s.height >= height && s.used + width <= WIDTH;
        let best = self
            .shelves
            .iter_mut()
            .filter(fits)
            .min_by_key(|s| s.height);
        // A much higher shelf would waste the space above.
        if let Some(shelf) = best
            && shelf.height <= height + height / 4 + 2
        {
            let left = shelf.used;
            shelf.used += width;
            return Some([left, shelf.top]);
        }
        let top = self.shelves.last().map_or(0, |s| s.top + s.height);
        while top + height > self.height {
            if self.height == MAX_HEIGHT {
                return None;
            }
            self.height *= 2;
            self.pixels.resize((WIDTH * self.height) as usize, 0);
            self.created = false;
        }
        self.shelves.push(Shelf {
            top,
            height,
            used: width,
        });
        Some([0, top])
    }

    /// Whether something did not fit.
    pub fn is_full(&self) -> bool {
        self.full
    }

    pub fn take_upload(&mut self) -> Option<Upload> {
        let [left, top, right, bottom] = self.changed.take()?;
        if !std::mem::replace(&mut self.created, true) {
            return Some(Upload {
                at: None,
                size: [WIDTH, self.height],
                pixels: Pixels::Mask(self.pixels.clone()),
            });
        }
        let rows = self.pixels.as_chunks::<{ WIDTH as usize }>().0.iter();
        let rows = rows.skip(top as usize).take((bottom - top) as usize);
        let columns = left as usize..right as usize;
        Some(Upload {
            at: Some([left, top]),
            size: [right - left, bottom - top],
            pixels: Pixels::Mask(
                rows.flat_map(|row| &row[columns.clone()])
                    .copied()
                    .collect(),
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_grows_until_it_is_full() {
        let mut atlas = Atlas::default();
        let glyph = [255; 50 * 50];
        let mut places = std::collections::HashSet::new();
        while let Some(at) = atlas.add([50, 50], &glyph) {
            assert!(places.insert(at), "two glyphs at {at:?}");
        }
        assert!(places.len() > 700, "{}", places.len());
        assert!(atlas.is_full());
        assert_eq!(atlas.height, MAX_HEIGHT);
    }

    #[test]
    fn only_the_changed_part_is_uploaded() {
        let mut atlas = Atlas::default();
        assert!(atlas.take_upload().is_some_and(|u| u.at.is_none()));
        assert!(atlas.take_upload().is_none());
        let at = atlas.add([3, 9], &[7; 27]).expect("there is room");
        let upload = atlas.take_upload().expect("a glyph was added");
        assert_eq!(upload.at, Some(at.map(u32::from)));
        assert_eq!(upload.size, [3, 9]);
        assert_eq!(upload.bytes(), 27);
    }
}
