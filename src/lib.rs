//! Whiplash is a declarative GUI toolkit for Rust.

mod color;
mod easing;
mod error;
mod geometry;
mod reactive;

pub use color::{Color, Gradient};
pub use easing::{Easing, damp, lerp, smoothstep};
pub use error::{Error, ErrorKind};
pub use geometry::{Constraints, Corners, Insets, Point, Rect, Size};
pub use reactive::sender::SignalSender;
pub use reactive::timer::{Timer, timer};
pub use reactive::{Scope, Signal, batch, effect, on_cleanup, signal, untrack};
