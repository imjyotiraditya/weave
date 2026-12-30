//! On/off switches.

use super::tinted;
use crate::color::Color;
use crate::geometry::{Rect, Size};
use crate::graphics::paint::PaintContext;
use crate::reactive::Signal;
use crate::theme::Theme;
use crate::tree::element::Element;
use crate::tree::style::Style;
use crate::tree::{Invalidate, Tree, assign, bind_element};
use crate::views::{IntoProp, Styled, node_widget};

/// Duration of the knob's slide, in seconds.
const ANIMATION: f32 = 0.18;
/// Gap between the knob and the track's edge.
const INSET: f32 = 3.0;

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
            self.progress = if checked { 1.0 } else { 0.0 };
        }
        assign(&mut self.checked, checked)
    }

    fn target(&self) -> f32 {
        if self.checked { 1.0 } else { 0.0 }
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
        let highlight = cx.highlight_opacity();
        let mirrored = cx.theme().right_to_left;
        let pressed = cx.is_pressed();
        let (track, knob_color, k) = {
            let theme = cx.theme();
            let c = &theme.colors;
            let track = c.border_strong.lerp(c.accent, t);
            (
                tinted(theme, track, highlight),
                c.surface,
                theme.components.switch.clone(),
            )
        };

        let rect = cx.bounds();
        let radius = rect.height() / 2.0;
        cx.fill_rect(rect, radius, track);

        // The knob slides across and stretches while pressed.
        let width = k.knob + if pressed { k.knob_stretch } else { 0.0 };
        let travel = rect.width() - 2.0 * INSET - width;
        let knob = Rect::new(
            rect.x() + INSET + travel * if mirrored { 1.0 - t } else { t },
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
        let element = SwitchElement {
            checked: false,
            progress: 0.0,
            started: false,
        };
        let node = Tree::create(Box::new(element), Style::default());
        bind_element(
            node,
            checked.into_prop(),
            Invalidate::Paint,
            |e: &mut SwitchElement, v| e.set(v),
        );
        Self { node }
            // The track tints itself on hover and press.
            .highlight(Color::TRANSPARENT)
            .on_click(move || checked.update(|v| *v = !*v))
    }
}
