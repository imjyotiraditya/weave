//! On/off switches.

use super::tinted;
use crate::color::Color;
use crate::geometry::{Rect, Size};
use crate::graphics::paint::PaintContext;
use crate::reactive::Signal;
use crate::theme::Theme;
use crate::tree::element::Element;
use crate::tree::{Tree, assign};
use crate::views::{Styled, element_props, node_widget};

/// Duration of the knob's slide, in seconds.
const ANIMATION: f32 = 0.18;
/// Gap between the knob and the track's edge.
const INSET: f32 = 3.0;

#[derive(Default)]
pub(crate) struct SwitchElement {
    pub checked: bool,
    /// Animation position, 0.0 (off) to 1.0 (on).
    progress: f32,
    started: bool,
}

impl SwitchElement {
    fn set(&mut self, checked: bool) -> bool {
        if !self.started {
            // The first value is shown without animating.
            self.started = true;
            self.progress = f32::from(checked);
        }
        assign(&mut self.checked, checked)
    }

    fn target(&self) -> f32 {
        f32::from(self.checked)
    }
}

/// Eases out: fast at the start, settling at the end.
fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

impl Element for SwitchElement {
    fn measure(&mut self, theme: &Theme, _: Size) -> Size {
        let k = &theme.components.switch;
        Size::new(k.width, k.height)
    }

    fn animate(&mut self, dt: f32) -> bool {
        let step = dt / ANIMATION;
        let target = self.target();
        self.progress = if self.progress < target {
            (self.progress + step).min(target)
        } else {
            (self.progress - step).max(target)
        };
        self.is_animating()
    }

    fn is_animating(&self) -> bool {
        self.progress != self.target()
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let t = ease_out(self.progress);
        let theme = cx.theme();
        let (c, k) = (&theme.colors, theme.components.switch.clone());
        let (track, knob_color) = (c.border_strong.lerp(c.accent, t), c.surface);
        let track = tinted(theme, track, cx.highlight_opacity());
        let share = theme.share_from_left(t);

        let rect = cx.bounds();
        let radius = rect.height() / 2.0;
        cx.fill_rect(rect, radius, track);

        // The knob slides across and stretches while pressed.
        let width = k.knob + if cx.is_pressed() { k.knob_stretch } else { 0.0 };
        let travel = rect.width() - 2.0 * INSET - width;
        let knob = Rect::new(
            rect.x() + INSET + travel * share,
            rect.center().y - k.knob / 2.0,
            width,
            k.knob,
        );
        cx.fill_rect(knob, k.knob / 2.0, knob_color);
    }
}

node_widget!(
    /// An on/off switch bound to a boolean signal, which it toggles when
    /// clicked. The knob slides between the two states.
    Switch
);

impl Switch {
    /// A switch that shows and changes `checked`.
    pub fn new(checked: Signal<bool>) -> Self {
        let node = Tree::leaf(SwitchElement::default());
        Self { node }
            .checked(checked)
            // The track tints itself on hover and press.
            .highlight(Color::TRANSPARENT)
            .on_click(move || checked.update(|v| *v = !*v))
    }
}

element_props! {
    Switch, SwitchElement {
        checked: bool => Paint, |e, v| e.set(v);
    }
}
