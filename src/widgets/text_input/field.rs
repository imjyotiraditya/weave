//! The text inside a [`TextInput`](super::TextInput).

use unicode_segmentation::UnicodeSegmentation;

use crate::app::keyboard::Preedit;
use crate::geometry::{Point, Rect, Size};
use crate::graphics::paint::PaintContext;
use crate::text::editor::Line;
use crate::text::{Stop, TextLayout, caret_stops, layout_text};
use crate::theme::Theme;
use crate::tree::element::Element;

/// Width used when the parent offers unbounded space.
const FALLBACK_WIDTH: f32 = 200.0;
const CARET_WIDTH: f32 = 1.5;
/// Stands for each letter of a secret text.
const MASK: &str = "\u{2022}";

#[derive(Default)]
pub struct Field {
    pub line: Line,
    pub preedit: Preedit,
    pub placeholder: String,
    pub secret: bool,
    pub focused: bool,
    pub caret_on: bool,
    layout: TextLayout,
    hint: TextLayout,
    /// Where the caret can be in the text as shown, by its bytes.
    stops: Vec<Stop>,
    /// How far the text is moved left to keep the caret in view.
    scrolled: f32,
}

impl Field {
    /// The text with what is being composed in it.
    fn shown(&self) -> String {
        let (before, after) = self.line.text.split_at(self.line.caret);
        [before, &self.preedit.text, after].concat()
    }

    /// The caret among the bytes of what is shown.
    fn shown_caret(&self) -> usize {
        self.line.caret + self.preedit.caret.min(self.preedit.text.len())
    }

    /// The left side of the byte `at` of what is shown.
    fn x_of(&self, at: usize) -> f32 {
        let after = self.stops.partition_point(|stop| stop.at <= at);
        let stop = after.checked_sub(1).and_then(|i| self.stops.get(i));
        stop.map_or(0.0, |stop| stop.x)
    }

    /// The byte of the text closest to `x` from the left side of the field.
    pub fn byte_at(&self, x: f32) -> usize {
        let away = |stop: &&Stop| (stop.x - self.scrolled - x).abs();
        let closest = self.stops.iter().min_by(|a, b| away(a).total_cmp(&away(b)));
        let at = closest.map_or(0, |stop| stop.at);
        // What is being composed is not part of the text.
        let composed = at.saturating_sub(self.line.caret);
        at - composed.min(self.preedit.text.len())
    }

    /// The caret, relative to the field.
    pub fn caret(&self) -> Rect {
        let x = self.x_of(self.shown_caret()) - self.scrolled;
        Rect::new(x, 0.0, CARET_WIDTH, self.layout.size.height)
    }
}

impl Element for Field {
    fn measure(&mut self, theme: &Theme, available: Size) -> Size {
        let font = theme.font(theme.components.text_input.text);
        let shown = self.shown();
        if self.secret {
            let letters = shown.grapheme_indices(true).map(|(at, _)| at);
            let places = Vec::from_iter(letters.chain([shown.len()]));
            let masked = MASK.repeat(places.len() - 1);
            self.stops = caret_stops(&masked, &font);
            for (stop, at) in self.stops.iter_mut().zip(places) {
                stop.at = at;
            }
            self.layout = layout_text(&masked, &font, f32::INFINITY, Some(1));
        } else {
            self.stops = caret_stops(&shown, &font);
            self.layout = layout_text(&shown, &font, f32::INFINITY, Some(1));
        }
        let hint = if shown.is_empty() {
            &self.placeholder
        } else {
            ""
        };
        self.hint = layout_text(hint, &font, f32::INFINITY, Some(1));

        let width = if available.width.is_finite() {
            available.width
        } else {
            FALLBACK_WIDTH
        };
        let caret = self.x_of(self.shown_caret());
        let end = self.stops.last().map_or(0.0, |stop| stop.x);
        let in_view = self.scrolled.max(caret + CARET_WIDTH - width).min(caret);
        self.scrolled = in_view.min(end + CARET_WIDTH - width).max(0.0);
        Size::new(width, self.layout.size.height)
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let c = cx.theme().colors.clone();
        let bounds = cx.bounds();
        let left = bounds.x() - self.scrolled;
        let between = |from: usize, to: usize| {
            let (from, to) = (self.x_of(from), self.x_of(to));
            Rect::new(left + from, bounds.y(), to - from, bounds.height())
        };
        let selection = self.line.selection();
        if self.focused && !selection.is_empty() {
            let area = between(selection.start, selection.end);
            cx.fill_rect(area, 0.0, c.accent_soft);
        }
        cx.draw_text(&self.hint, bounds.origin, c.text_muted);
        cx.draw_text(&self.layout, Point::new(left, bounds.y()), c.text);
        if !self.preedit.text.is_empty() {
            let start = self.line.caret;
            let area = between(start, start + self.preedit.text.len());
            let line = Rect::new(area.x(), area.bottom() - 2.0, area.width(), 1.0);
            cx.fill_rect(line, 0.0, c.text);
        }
        if self.focused && self.caret_on {
            let caret = self.caret().translate(bounds.origin);
            cx.fill_rect(caret, 0.0, c.accent);
        }
    }
}
