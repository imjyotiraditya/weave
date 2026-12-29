//! Whiplash is a declarative GUI toolkit for Rust.

mod color;
mod easing;
mod error;
mod geometry;
mod graphics;
mod reactive;
mod text;

pub use color::{Color, Gradient};
pub use easing::{Easing, damp, lerp, smoothstep};
pub use error::{Error, ErrorKind};
pub use geometry::{Constraints, Corners, Insets, Point, Rect, Size};
pub use graphics::image::ImageSource;
pub use graphics::mesh::Mesh;
pub use reactive::sender::SignalSender;
pub use reactive::timer::{Timer, timer};
pub use reactive::{Scope, Signal, batch, effect, on_cleanup, signal, untrack};
pub use text::{Font, FontWeight, register_font};
