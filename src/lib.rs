//! Whiplash is a declarative GUI toolkit for Rust.

mod color;
mod easing;
mod error;
mod geometry;

pub use color::{Color, Gradient};
pub use easing::{Easing, damp, lerp, smoothstep};
pub use error::{Error, ErrorKind};
pub use geometry::{Constraints, Corners, Insets, Point, Rect, Size};
