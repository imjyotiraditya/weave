//! Images: where they come from, their sizes, and their textures.

mod cache;
mod decode;

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

pub(crate) use self::cache::Images;
use crate::geometry::Size;

/// Where an image's encoded bytes come from: PNG or JPEG, and with the
/// matching crate features WebP and SVG.
#[derive(Clone, Debug)]
pub enum ImageSource {
    /// A file, read when first drawn.
    File(PathBuf),
    /// Bytes embedded in the binary, e.g. with `include_bytes!`.
    Static(&'static [u8]),
}

/// Embedded bytes are compared by address: reading them all on every lookup
/// would cost more than drawing the image.
impl PartialEq for ImageSource {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::File(a), Self::File(b)) => a == b,
            (Self::Static(a), Self::Static(b)) => std::ptr::eq(*a, *b),
            _ => false,
        }
    }
}

impl Eq for ImageSource {}

impl Hash for ImageSource {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Self::File(path) => path.hash(state),
            Self::Static(bytes) => std::ptr::hash(*bytes, state),
        }
    }
}

impl From<&str> for ImageSource {
    fn from(path: &str) -> Self {
        Self::File(path.into())
    }
}

impl From<String> for ImageSource {
    fn from(path: String) -> Self {
        Self::File(path.into())
    }
}

impl From<PathBuf> for ImageSource {
    fn from(path: PathBuf) -> Self {
        Self::File(path)
    }
}

impl From<&'static [u8]> for ImageSource {
    fn from(bytes: &'static [u8]) -> Self {
        Self::Static(bytes)
    }
}

impl<const N: usize> From<&'static [u8; N]> for ImageSource {
    fn from(bytes: &'static [u8; N]) -> Self {
        Self::Static(bytes)
    }
}

/// What an image is made of, which decides how it is drawn sharply.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Info {
    size: Size,
    /// Drawn from shapes, so it can be rendered at any size.
    vector: bool,
}

thread_local! {
    static INFO: RefCell<HashMap<ImageSource, Info>> = RefCell::new(HashMap::new());
}

impl ImageSource {
    /// The image's size in pixels, read from its header and cached.
    /// Unreadable images report zero.
    pub fn size(&self) -> Size {
        self.info().size
    }

    fn info(&self) -> Info {
        if let Some(info) = INFO.with_borrow(|s| s.get(self).copied()) {
            return info;
        }
        let info = self.read_info();
        INFO.with_borrow_mut(|s| s.insert(self.clone(), info));
        info
    }
}
