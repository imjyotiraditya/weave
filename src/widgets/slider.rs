//! Sliders for picking a value from a range.

use winit::keyboard::{Key, NamedKey};

use super::tinted;
use crate::app::input::PointerPhase;
use crate::color::Color;
use crate::geometry::{Point, Rect, Size};
use crate::graphics::paint::{Anchor, PaintContext};
use crate::reactive::Signal;
use crate::text::{Font, FontWeight};
use crate::theme::{Theme, theme};
use crate::tree::element::Element;
use crate::tree::style::Style;
use crate::tree::{Invalidate, Tree, assign, bind_element, with_tree};
use crate::views::{IntoProp, Prop, Styled, node_widget};

/// Width used when the parent offers unbounded space.
const FALLBACK_WIDTH: f32 = 200.0;
/// Height of the node, which is taller than the knob to make it easy to hit.
const TOUCH_HEIGHT: f32 = 32.0;
pub(crate) struct SliderElement {
    /// Position from 0.0 to 1.0.
    pub value: f32,
    /// Colour of the filled part; the accent if not set.
    color: Option<Color>,
    /// Text shown on the knob for a value.
    pub label: Option<fn(f32) -> String>,
}

impl SliderElement {
    /// How far an arrow key moves the value.
    pub const STEP: f32 = 0.05;
}

impl Element for SliderElement {
    fn measure(&mut self, theme: &Theme, available: Size) -> Size {
        let k = &theme.components.slider;
        let width = if available.width.is_finite() {
            available.width
        } else {
            FALLBACK_WIDTH
        };
        Size::new(width, TOUCH_HEIGHT.max(k.knob).max(k.track_height))
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let highlight = cx.highlight_opacity();
        let (c, k, knob_fill) = {
            let theme = cx.theme();
            (
                theme.colors.clone(),
                theme.components.slider.clone(),
                tinted(
                    theme,
                    theme
                        .components
                        .slider
                        .knob_color
                        .unwrap_or(theme.colors.surface),
                    highlight,
                ),
            )
        };
        let rect = cx.bounds();
        let r = k.knob / 2.0;
        let half = k.track_height / 2.0;
        // The knob travels between the ends of the track, inside a thicker one.
        let end = r.max(half);
        let mirrored = cx.theme().right_to_left;
        let share = if mirrored {
            1.0 - self.value
        } else {
            self.value
        };
        let x = rect.x() + end + (rect.width() - 2.0 * end) * share;
        let y = rect.center().y;
        let track = |x0: f32, x1: f32| Rect::new(x0, y - half, (x1 - x0).max(0.0), k.track_height);

        cx.fill_rect(track(rect.x(), rect.right()), half, c.surface_sunken);
        if self.value > 0.0 {
            let fill = self.color.unwrap_or(c.accent);
            let filled = if mirrored {
                track(x - half, rect.right())
            } else {
                track(rect.x(), x + half)
            };
            cx.fill_rect(filled, half, fill);
        }

        // The knob: a disc with a hairline, tinted on hover.
        let center = Point::new(x, y);
        cx.fill_circle(center, r, knob_fill);
        let ring = Rect::new(x - r, y - r, k.knob, k.knob);
        cx.stroke_rect(ring, r, 1.0, c.border_strong);
        if let Some(label) = self.label {
            let family = &cx.theme().typography.family;
            let font = Font::new(family, FontWeight::MEDIUM, k.knob * 0.42);
            cx.text(center, Anchor::CENTER, &label(self.value), &font, c.text);
        }
    }
}

node_widget!(
    /// A horizontal slider bound to a signal holding a value from 0.0 to 1.0.
    /// It fills the width it is given; pressing or dragging anywhere on it
    /// moves the value there, and so do the arrow keys while it has the focus.
    Slider
);

impl Slider {
    /// A slider that shows and changes `value`, from 0 to 1.
    pub fn new(value: Signal<f32>) -> Self {
        let node = Tree::create(
            Box::new(SliderElement {
                value: 0.0,
                color: None,
                label: None,
            }),
            Style::default(),
        );
        bind_element(
            node,
            value.into_prop(),
            Invalidate::Paint,
            |e: &mut SliderElement, v| assign(&mut e.value, v.clamp(0.0, 1.0)),
        );
        with_tree(|t| t.nodes[node].focusable = true);
        Self { node }
            // The knob tints itself on hover and press.
            .highlight(Color::TRANSPARENT)
            .on_pointer(move |event| {
                let dragging = matches!(event.phase, PointerPhase::Down | PointerPhase::Move);
                if dragging && event.size.width > 0.0 {
                    let share = (event.position.x / event.size.width).clamp(0.0, 1.0);
                    value.set(if theme().right_to_left {
                        1.0 - share
                    } else {
                        share
                    });
                }
            })
            .on_key(move |event| {
                const STEP: f32 = SliderElement::STEP;
                let now = value.get_untracked();
                let right = if theme().right_to_left { -STEP } else { STEP };
                let to = match event.key {
                    _ if !event.pressed => return false,
                    Key::Named(NamedKey::ArrowLeft) => now - right,
                    Key::Named(NamedKey::ArrowRight) => now + right,
                    Key::Named(NamedKey::ArrowDown) => now - STEP,
                    Key::Named(NamedKey::ArrowUp) => now + STEP,
                    Key::Named(NamedKey::Home) => 0.0,
                    Key::Named(NamedKey::End) => 1.0,
                    _ => return false,
                };
                value.set(to.clamp(0.0, 1.0));
                true
            })
    }

    /// Shows the value on the knob, as text made by `label`.
    pub fn label(self, label: fn(f32) -> String) -> Self {
        bind_element(
            self.node,
            Prop::Static(label),
            Invalidate::Paint,
            |e: &mut SliderElement, v| {
                e.label = Some(v);
                true
            },
        );
        self
    }

    /// Colour of the filled part of the track. Defaults to the accent.
    pub fn color(self, color: impl IntoProp<Color>) -> Self {
        bind_element(
            self.node,
            color.into_prop(),
            Invalidate::Paint,
            |e: &mut SliderElement, v| assign(&mut e.color, Some(v)),
        );
        self
    }
}
