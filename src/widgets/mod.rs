//! Themed widgets. Each takes its colours and metrics from the installed
//! [`Theme`]. Interactive ones step their fill toward the text colour on hover
//! and press, and fade as a whole while disabled.

mod button;
mod card;
mod chip;
mod divider;
mod icon;
mod icon_button;
mod segmented;
mod slider;
mod switch;
mod text_input;

pub use button::{Button, ButtonKind};
pub use card::Card;
pub use chip::Chip;
pub use divider::{Divider, VerticalDivider};
pub use icon::Icon;
pub use icon_button::IconButton;
pub use segmented::Segmented;
pub use slider::Slider;
pub use switch::Switch;
pub use text_input::TextInput;

#[cfg(feature = "accessibility")]
pub(crate) use {slider::SliderElement, switch::SwitchElement, text_input::Field};

use crate::color::Color;
use crate::theme::Theme;

/// Large enough to make any shape fully round once clamped to its size.
const ROUND: f32 = 1.0e4;

/// `color` stepped toward the ink by the highlight opacity, for elements
/// that draw their own fill.
fn tinted(theme: &Theme, color: Color, highlight: f32) -> Color {
    color.lerp(theme.colors.text, highlight)
}
