//! Whiplash is a declarative GUI toolkit for Rust.

// The macros name this crate, and it uses them itself.
extern crate self as whiplash;

mod app;
mod color;
mod easing;
mod error;
mod geometry;
mod graphics;
mod reactive;
mod text;
mod theme;
mod tree;
mod views;

pub use app::input::{PointerEvent, PointerPhase};
pub use color::{Color, Gradient};
pub use easing::{Easing, damp, lerp, smoothstep};
pub use error::{Error, ErrorKind};
pub use geometry::{Constraints, Corners, Insets, Point, Rect, Size};
pub use graphics::image::ImageSource;
pub use graphics::mesh::Mesh;
pub use graphics::paint::{Anchor, PaintContext};
pub use reactive::sender::SignalSender;
pub use reactive::timer::{Timer, timer};
pub use reactive::{Scope, Signal, batch, effect, on_cleanup, signal, untrack};
pub use text::{Font, FontWeight, register_font};
pub use theme::{
    ButtonTokens, CardTokens, ChipTokens, ComponentTokens, IconButtonTokens, InteractionTokens,
    Palette, SliderTokens, SwitchTokens, TextRole, TextStyle, Theme, TypeToken, Typography,
    set_theme, theme,
};
pub use tree::NodeId;
pub use tree::element::Element;
pub use tree::style::{Align, Border, Justify, Layout, Length, Style};
#[doc(hidden)]
pub use views::component;
pub use views::component::Children;
pub use views::{
    Canvas, Column, Container, Custom, Fragment, Image, IntoProp, Prop, Row, Spacer, Stack, Styled,
    Text, View,
};

pub use whiplash_macros::component;

pub use whiplash_macros::view;
