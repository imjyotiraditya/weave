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

pub use button::{Button, ButtonKind};
pub use card::Card;
pub use chip::Chip;
pub use divider::{Divider, VerticalDivider};
pub use icon::Icon;
pub use icon_button::IconButton;
pub use segmented::Segmented;
pub use slider::Slider;
pub use switch::Switch;

use std::rc::Rc;

use crate::color::Color;
use crate::reactive::Signal;
use crate::theme::{Theme, theme};

/// Large enough to make any shape fully round once clamped to its size.
const ROUND: f32 = 1.0e4;

/// The opacity of a control: full while enabled, faded while not.
fn enabled_opacity(enabled: Signal<bool>) -> impl Fn() -> f32 + 'static {
    move || {
        if enabled.get() {
            1.0
        } else {
            theme().components.interaction.disabled_opacity
        }
    }
}

/// Wraps a click handler so it only runs while `enabled` is true.
fn gated(enabled: Signal<bool>, f: impl Fn() + 'static) -> impl Fn() + 'static {
    let f = Rc::new(f);
    move || {
        if enabled.get_untracked() {
            f()
        }
    }
}

/// `color` stepped toward the ink by the highlight opacity, for elements
/// that draw their own fill.
fn tinted(theme: &Theme, color: Color, highlight: f32) -> Color {
    color.lerp(theme.colors.text, highlight)
}
