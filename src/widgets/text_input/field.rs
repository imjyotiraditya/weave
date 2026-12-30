//! The text inside a [`TextInput`](super::TextInput).

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use crate::app::keyboard::{Preedit, TypingArea};
use crate::geometry::{Point, Rect, Size};
use crate::graphics::paint::PaintContext;
use crate::text::editor::Line;
use crate::text::{Stop, TextLayout, layout_editable, layout_text};
use crate::theme::Theme;
use crate::tree::element::Element;

/// Width used when the parent offers unbounded space.
const FALLBACK_WIDTH: f32 = 200.0;
const CARET_WIDTH: f32 = 1.5;
/// Stands for each letter of a secret text.
pub(super) const MASK: &str = "\u{2022}";

/// Bytes before the caret that input methods are told at most, far less than
/// fit into a message on Wayland.
const CONTEXT: usize = 1000;

/// A step to another line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineMotion {
    /// This many lines down, or up if negative.
    By(isize),
    Start,
    End,
}

#[derive(Default)]
pub struct Field {
    pub line: Line,
    pub preedit: Preedit,
    pub placeholder: String,
    pub secret: bool,
    pub focused: bool,
    pub caret_on: bool,
    /// Lines that show at once; a text of more than one wraps.
    pub lines: usize,
    layout: TextLayout,
    hint: TextLayout,
    /// Where the caret can be in the text as shown, by its bytes.
    pub(super) stops: Vec<Stop>,
    pub(super) line_height: f32,
    /// How far the text is moved right to start there.
    indent: f32,
    /// How far a single line is moved left to keep the caret in view.
    pub(super) scrolled: f32,
}

impl Field {
    /// The text with what is being composed in it.
    pub(super) fn shown(&self) -> String {
        let (before, after) = self.line.text.split_at(self.line.caret);
        [before, &self.preedit.text, after].concat()
    }

    /// The text as others may know it.
    #[cfg(feature = "accessibility")]
    pub fn told(&self) -> String {
        let shown = self.shown();
        if self.secret {
            MASK.repeat(shown.graphemes(true).count())
        } else {
            shown
        }
    }

    /// The caret among the bytes of what is shown.
    pub(super) fn shown_caret(&self) -> usize {
        self.line.caret + self.preedit.caret.min(self.preedit.text.len())
    }

    /// The place for the caret at a byte of what is shown, or before it.
    fn stop(&self, at: usize) -> Stop {
        let after = self.stops.partition_point(|stop| stop.at <= at);
        let stop = after.checked_sub(1).and_then(|i| self.stops.get(i));
        stop.copied().unwrap_or_default()
    }

    /// The places of one line.
    fn line_stops(&self, line: usize) -> &[Stop] {
        let start = self.stops.partition_point(|stop| stop.line < line);
        let end = self.stops.partition_point(|stop| stop.line <= line);
        &self.stops[start..end]
    }

    /// The byte of the text for one of what is shown.
    pub(super) fn typed(&self, at: usize) -> usize {
        let composed = at.saturating_sub(self.line.caret);
        at - composed.min(self.preedit.text.len())
    }

    fn closest(&self, line: usize, x: f32) -> usize {
        let away = |stop: &&Stop| (stop.x - x).abs();
        let stops = self.line_stops(line).iter();
        let closest = stops.min_by(|a, b| away(a).total_cmp(&away(b)));
        self.typed(closest.map_or(0, |stop| stop.at))
    }

    /// The byte of the text closest to a point of the field.
    pub fn byte_at(&self, point: Point) -> usize {
        let last = self.stops.last().map_or(0, |stop| stop.line);
        let line = (point.y / self.line_height).max(0.0) as usize;
        self.closest(line.min(last), point.x + self.scrolled)
    }

    /// Where the caret goes in another line. Going up or down it aims for
    /// `aim`, or if there is none for the place it is at, which is returned.
    pub fn beside(&self, motion: LineMotion, aim: Option<f32>) -> (usize, f32) {
        let now = self.stop(self.shown_caret());
        let aim = aim.unwrap_or(now.x);
        let here = self.line_stops(now.line);
        let of = |stop: Option<&Stop>| self.typed(stop.map_or(0, |stop| stop.at));
        let at = match motion {
            LineMotion::Start => of(here.first()),
            LineMotion::End => of(here.last()),
            LineMotion::By(lines) => {
                let last = self.stops.last().map_or(0, |stop| stop.line);
                match now.line.checked_add_signed(lines) {
                    None => 0,
                    Some(line) if line > last => self.line.text.len(),
                    Some(line) => self.closest(line, aim),
                }
            }
        };
        (at, aim)
    }

    /// What an input method needs to know.
    pub fn typing_area(&self) -> TypingArea {
        let before = self.line.before_caret(CONTEXT);
        TypingArea {
            caret: self.caret(),
            secret: self.secret,
            before_start: before.start,
            before: self.line.text[before].to_owned(),
            composing: !self.preedit.text.is_empty(),
        }
    }

    /// The caret, relative to the field.
    fn caret(&self) -> Rect {
        let stop = self.stop(self.shown_caret());
        let y = stop.line as f32 * self.line_height;
        Rect::new(stop.x - self.scrolled, y, CARET_WIDTH, self.line_height)
    }

    /// Whether the caret is in text that starts on the right.
    pub fn is_right_to_left(&self) -> bool {
        self.stop(self.shown_caret()).right_to_left
    }

    /// The areas behind the letters in the bytes `range` of what is shown.
    fn areas(&self, range: Range<usize>) -> Vec<Rect> {
        let mut areas: Vec<Rect> = Vec::new();
        for stop in self.stops.iter().filter(|stop| range.contains(&stop.at)) {
            let (left, right) = (stop.x.min(stop.end), stop.x.max(stop.end));
            let y = stop.line as f32 * self.line_height;
            let area = Rect::new(left, y, right - left, self.line_height);
            match areas.last_mut() {
                Some(last) if last.y() == y && touch(last, &area) => *last = last.union(&area),
                _ => areas.push(area),
            }
        }
        areas
    }
}

/// Whether the sides of two letters are the same, as far as numbers are exact.
fn touch(a: &Rect, b: &Rect) -> bool {
    let same = |a: f32, b: f32| (a - b).abs() < 0.01;
    same(a.right(), b.x()) || same(a.x(), b.right())
}

impl Element for Field {
    fn measure(&mut self, theme: &Theme, available: Size) -> Size {
        let style = theme.components.text_input.text;
        let font = theme.font(style);
        let width = if available.width.is_finite() {
            available.width
        } else {
            FALLBACK_WIDTH
        };
        let (wrap, limit) = if self.lines > 1 {
            (width - CARET_WIDTH, None)
        } else {
            (f32::INFINITY, Some(1))
        };
        let shown = self.shown();
        if self.secret {
            let letters = shown.grapheme_indices(true).map(|(at, _)| at);
            let places = Vec::from_iter(letters.chain([shown.len()]));
            let masked = MASK.repeat(places.len() - 1);
            (self.layout, self.stops) = layout_editable(&masked, &font, wrap, limit);
            for (stop, at) in self.stops.iter_mut().zip(places) {
                stop.at = at;
            }
        } else {
            (self.layout, self.stops) = layout_editable(&shown, &font, wrap, limit);
        }
        let hint = if shown.is_empty() {
            &self.placeholder
        } else {
            ""
        };
        self.hint = layout_text(hint, &font, wrap, limit);
        self.line_height = theme.line_height(style);
        // Without text the caret is where the placeholder starts.
        self.layout.right_to_left |= self.hint.right_to_left;
        self.indent = self.layout.indent(width - CARET_WIDTH);
        for stop in &mut self.stops {
            stop.x += self.indent;
            stop.end += self.indent;
        }

        if self.lines > 1 {
            self.scrolled = 0.0;
        } else {
            let caret = self.stop(self.shown_caret()).x;
            let end = self.stops.iter().map(|stop| stop.x).fold(0.0, f32::max);
            let in_view = self.scrolled.max(caret + CARET_WIDTH - width).min(caret);
            self.scrolled = in_view.min(end + CARET_WIDTH - width).max(0.0);
        }
        Size::new(width, self.layout.size.height.max(self.hint.size.height))
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let c = cx.theme().colors.clone();
        let bounds = cx.bounds();
        let origin = bounds.origin - Point::new(self.scrolled, 0.0);
        let selection = self.line.selection();
        if self.focused && !selection.is_empty() {
            for area in self.areas(selection) {
                cx.fill_rect(area.translate(origin), 0.0, c.accent_soft);
            }
        }
        let indent = Point::new(self.hint.indent(bounds.width() - CARET_WIDTH), 0.0);
        cx.draw_text(&self.hint, bounds.origin + indent, c.text_muted);
        cx.draw_text(&self.layout, origin + Point::new(self.indent, 0.0), c.text);
        if !self.preedit.text.is_empty() {
            let start = self.line.caret;
            for area in self.areas(start..start + self.preedit.text.len()) {
                let line = Rect::new(area.x(), area.bottom() - 2.0, area.width(), 1.0);
                cx.fill_rect(line.translate(origin), 0.0, c.text);
            }
        }
        if self.focused && self.caret_on {
            cx.fill_rect(self.caret().translate(bounds.origin), 0.0, c.accent);
        }
    }
}
