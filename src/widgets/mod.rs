//! Themed widgets. Each takes its colours and metrics from the installed
//! [`Theme`]. Interactive ones step their fill toward the text colour on hover
//! and press, and fade as a whole while disabled.

mod button;
mod card;
mod checkbox;
mod chip;
mod dialog;
mod divider;
mod icon;
mod icon_button;
mod menu;
mod progress;
mod segmented;
mod select;
mod slider;
mod switch;
mod text_input;

pub use button::{Button, ButtonKind};
pub use card::Card;
pub use checkbox::Checkbox;
pub use chip::Chip;
pub use dialog::Dialog;
pub use divider::{Divider, VerticalDivider};
pub use icon::Icon;
pub use icon_button::IconButton;
pub use menu::{Menu, MenuItem};
pub use progress::Progress;
pub use segmented::Segmented;
pub use select::Select;
pub use slider::Slider;
pub use switch::Switch;
pub use text_input::TextInput;

#[cfg(feature = "accessibility")]
pub(crate) use {
    progress::ProgressElement, slider::SliderElement, switch::SwitchElement, text_input::Field,
};

use crate::color::Color;
use crate::geometry::Size;
use crate::theme::Theme;

/// Large enough to make any shape fully round once clamped to its size.
const ROUND: f32 = 1.0e4;

/// The width of a widget that fills what it is given, or a useful one where that
/// has no end.
fn full_width(available: Size) -> f32 {
    if available.width.is_finite() {
        available.width
    } else {
        200.0
    }
}

/// `color` stepped toward the ink by the highlight opacity, for elements
/// that draw their own fill.
fn tinted(theme: &Theme, color: Color, highlight: f32) -> Color {
    color.lerp(theme.colors.text, highlight)
}
