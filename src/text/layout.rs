//! Placing the glyphs of a text in lines.

use std::cell::OnceCell;
use std::ops::Range;

use harfrust::Script;
use harfrust::unicode::script;
use unicode_linebreak::linebreaks;
use unicode_segmentation::UnicodeSegmentation;

use super::Font;
use super::fonts::{FONTS, Fonts};
use crate::geometry::{Point, Size};

#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub face: usize,
    pub id: u32,
    /// Where the pen is, on the baseline.
    pub at: Point,
}

/// Text broken into lines. Its colour is chosen when it is drawn.
#[derive(Clone, Debug, Default)]
pub struct TextLayout {
    pub glyphs: Vec<Glyph>,
    pub font_size: f32,
    pub size: Size,
    /// The top and bottom of the capital letters in the first line.
    pub capitals: Range<f32>,
}

/// A glyph before its line is known.
struct Shaped {
    glyph: Glyph,
    /// The byte its characters start at.
    start: usize,
    /// Its sides, from the start of the paragraph.
    left: f32,
    end: f32,
}

/// Breaks `text` into lines no wider than `max_width`. Newlines always break.
/// A single-line limit turns wrapping off, so the line keeps its full width.
pub fn layout_text(
    text: &str,
    font: &Font,
    max_width: f32,
    max_lines: Option<usize>,
) -> TextLayout {
    FONTS.with_borrow_mut(|fonts| fonts.layout(text, font, max_width, max_lines, |_| {}))
}

/// A place for the caret.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    /// The byte before which it is.
    pub at: usize,
    pub x: f32,
    pub line: usize,
}

/// Like [`layout_text`], and also returns every place for the caret, from the
/// start of the text to its end. Where a line is broken the caret is at the
/// start of the next one.
pub fn layout_editable(
    text: &str,
    font: &Font,
    max_width: f32,
    max_lines: Option<usize>,
) -> (TextLayout, Vec<Stop>) {
    let mut stops = Vec::new();
    let layout = FONTS.with_borrow_mut(|fonts| {
        fonts.layout(text, font, max_width, max_lines, |line| {
            line.add_stops(&mut stops)
        })
    });
    (layout, stops)
}

/// A line that was just laid out.
struct Line<'a> {
    paragraph: &'a str,
    /// Where the paragraph starts in the text.
    start: usize,
    glyphs: &'a [Shaped],
    /// Where the line starts and ends in the paragraph.
    range: Range<usize>,
    index: usize,
}

impl Line<'_> {
    fn add_stops(&self, stops: &mut Vec<Stop>) {
        let first = self.glyphs.first().map_or(0.0, |glyph| glyph.left);
        // The bytes that one or more glyphs stand for, and the sides of those.
        let mut clusters: Vec<(usize, f32, f32)> = Vec::new();
        for glyph in self.glyphs {
            match clusters.last_mut() {
                Some((start, _, right)) if *start == glyph.start => *right = glyph.end,
                _ => clusters.push((glyph.start, glyph.left, glyph.end)),
            }
        }
        let end = clusters.last().map_or(0.0, |&(_, _, right)| right - first);
        clusters.sort_by_key(|&(start, ..)| start);
        let place = |at: usize| {
            let next = clusters.partition_point(|&(start, ..)| start <= at);
            let cluster = next.checked_sub(1).and_then(|i| clusters.get(i));
            let Some(&(start, left, right)) = cluster else {
                return 0.0;
            };
            // Letters drawn as one glyph share its width.
            let after = clusters
                .get(next)
                .map_or(self.range.end, |&(start, ..)| start);
            let share = (at - start) as f32 / (after - start).max(1) as f32;
            left - first + (right - left) * share
        };
        let mut push = |at: usize, x: f32| {
            let (at, line) = (self.start + at, self.index);
            stops.push(Stop { at, x, line });
        };
        let letters = self.paragraph[self.range.clone()].grapheme_indices(true);
        for (at, _) in letters {
            let at = self.range.start + at;
            push(at, place(at));
        }
        if self.range.end == self.paragraph.len() {
            push(self.range.end, end);
        }
    }
}

impl Fonts {
    fn layout(
        &mut self,
        text: &str,
        font: &Font,
        max_width: f32,
        max_lines: Option<usize>,
        mut each: impl FnMut(Line<'_>),
    ) -> TextLayout {
        let Some(face) = font.face else {
            if !std::mem::replace(&mut self.missing, true) {
                log::warn!("text is not shown: no font is registered");
            }
            return TextLayout::default();
        };
        let metrics = self.faces[face].metrics;
        let to_pixel = |v: f32| (v * self.scale).round() / self.scale;
        let own_height = metrics.line * font.size;
        let height = to_pixel(font.line_height.unwrap_or(own_height));
        // Text is in the middle of a line that is higher than the font.
        let baseline = to_pixel(metrics.ascent * font.size + (height - own_height) / 2.0);
        let max_width = if max_lines == Some(1) {
            f32::INFINITY
        } else {
            max_width.max(1.0)
        };
        let max_lines = max_lines.map_or(usize::MAX, |n| n.max(1));

        let mut layout = TextLayout {
            font_size: font.size,
            capitals: baseline - to_pixel(metrics.capital * font.size)..baseline,
            ..TextLayout::default()
        };
        let mut lines = 0;
        let mut start = 0;
        for paragraph in text.split('\n') {
            let shaped = self.shape(paragraph, font, face);
            // Most texts fit into one line and never ask for these.
            let places = OnceCell::new();
            let may_break = |at: usize| {
                let all = || Vec::from_iter(linebreaks(paragraph).map(|(at, _)| at));
                places.get_or_init(all).binary_search(&at).is_ok()
            };
            let mut rest = &shaped[..];
            loop {
                if lines == max_lines {
                    break;
                }
                let count = fitting(paragraph, rest, max_width, may_break);
                let (line, after) = rest.split_at(count);
                let left = line.first().map_or(0.0, |s| s.glyph.at.x);
                let y = baseline + lines as f32 * height;
                layout.glyphs.extend(line.iter().map(|s| Glyph {
                    at: Point::new(s.glyph.at.x - left, s.glyph.at.y + y),
                    ..s.glyph
                }));
                // Spaces at the end of a wrapped line hang over.
                let wrapped = !after.is_empty();
                let is_space = |s: &&Shaped| wrapped && starts_with_space(&paragraph[s.start..]);
                let last = line.iter().rev().find(|s| !is_space(s));
                let width = last.map_or(0.0, |s| s.end - left);
                layout.size.width = layout.size.width.max(width);
                let byte = |glyphs: &[Shaped], other| glyphs.first().map_or(other, |s| s.start);
                each(Line {
                    paragraph,
                    start,
                    glyphs: line,
                    range: byte(line, 0)..byte(after, paragraph.len()),
                    index: lines,
                });
                lines += 1;
                rest = after;
                if rest.is_empty() {
                    break;
                }
            }
            start += paragraph.len() + 1;
        }
        layout.size = Size::new(layout.size.width.ceil(), lines as f32 * height);
        layout
    }

    /// The glyphs of a paragraph in one line.
    fn shape(&mut self, text: &str, font: &Font, first: usize) -> Vec<Shaped> {
        let mut shaped = Vec::with_capacity(text.len());
        let mut pen = 0.0;
        let mut buffer = self.shaping.take().unwrap_or_default();
        for (face, range) in runs(text, |c, before| self.face_for(c, first, before)) {
            buffer.clear();
            buffer.push_str(&text[range.clone()]);
            let face_index = face;
            let face = &mut self.faces[face];
            face.shape(&mut buffer);
            let unit = font.size / face.units_per_em;
            let glyphs = buffer.glyph_infos().iter().zip(buffer.glyph_positions());
            let mut cluster = None;
            for (info, position) in glyphs {
                if cluster.replace(info.cluster) != Some(info.cluster) && !shaped.is_empty() {
                    pen += font.tracking;
                }
                let left = pen;
                let offset = Point::new(position.x_offset as f32, -position.y_offset as f32) * unit;
                let at = Point::new(pen, 0.0) + offset;
                pen += position.x_advance as f32 * unit;
                shaped.push(Shaped {
                    glyph: Glyph {
                        face: face_index,
                        id: info.glyph_id,
                        at,
                    },
                    start: range.start + info.cluster as usize,
                    left,
                    end: pen,
                });
            }
        }
        self.shaping = Some(buffer);
        shaped
    }

    /// The face for a character: the text's own if it has it, or else the one
    /// used before or any other.
    fn face_for(&self, character: char, first: usize, before: Option<usize>) -> usize {
        let others = before.into_iter().chain(0..self.faces.len());
        std::iter::once(first)
            .chain(others)
            .find(|&face| self.faces[face].has(character))
            .unwrap_or(first)
    }
}

/// Splits text where the face or the script changes.
fn runs(text: &str, face_for: impl Fn(char, Option<usize>) -> usize) -> Vec<(usize, Range<usize>)> {
    let mut runs: Vec<(usize, Range<usize>)> = Vec::new();
    let mut of_run = Script::COMMON;
    for (start, character) in text.char_indices() {
        let end = start + character.len_utf8();
        let script = script(character.into());
        let last = runs.last_mut();
        // Marks and joiners belong to the character before.
        if script == Script::INHERITED
            && let Some((_, range)) = last
        {
            range.end = end;
            continue;
        }
        let face = face_for(character, last.as_ref().map(|run| run.0));
        let common = [Script::COMMON, Script::INHERITED];
        let fits = script == of_run || common.contains(&script) || common.contains(&of_run);
        match last {
            Some((face_before, range)) if *face_before == face && fits => range.end = end,
            _ => {
                runs.push((face, start..end));
                of_run = Script::COMMON;
            }
        }
        if !common.contains(&script) {
            of_run = script;
        }
    }
    runs
}

fn starts_with_space(text: &str) -> bool {
    text.starts_with(char::is_whitespace)
}

/// How many of the glyphs fit into a line: up to the last place where a line
/// may end, or as many as possible if there is none.
fn fitting(
    text: &str,
    glyphs: &[Shaped],
    max_width: f32,
    may_break: impl Fn(usize) -> bool,
) -> usize {
    let Some(first) = glyphs.first() else {
        return 0;
    };
    let limit = first.glyph.at.x + max_width;
    if glyphs.last().is_some_and(|last| last.end <= limit) {
        return glyphs.len();
    }
    let mut place = None;
    for (i, glyph) in glyphs.iter().enumerate() {
        // Glyphs made of the same characters stay together.
        let is_new = i > 0 && glyphs[i - 1].start != glyph.start;
        if is_new && may_break(glyph.start) {
            place = Some(i);
        }
        if glyph.end > limit && !starts_with_space(&text[glyph.start..]) {
            let whole = |&i: &usize| glyphs[i - 1].start != glyphs[i].start;
            // At least the first one, however narrow the line is.
            let anywhere = (1..=i).rev().chain(i + 1..glyphs.len()).find(whole);
            return place.or(anywhere).unwrap_or(glyphs.len());
        }
    }
    glyphs.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{FontWeight, register_font};

    fn font() -> Font {
        let data = epaint_default_fonts::UBUNTU_LIGHT;
        register_font("Ubuntu", FontWeight::REGULAR, data).expect("the font is valid");
        Font::new("Ubuntu", FontWeight::REGULAR, 16.0)
    }

    fn lines(text: &str, width: f32) -> usize {
        let font = font().line_height(20.0);
        (layout_text(text, &font, width, None).size.height / 20.0) as usize
    }

    #[test]
    fn lines_end_between_words() {
        assert_eq!(lines("one two three", f32::INFINITY), 1);
        assert_eq!(lines("one two three", 60.0), 2);
        assert_eq!(lines("one\n\ntwo", f32::INFINITY), 3);
        assert_eq!(lines("", 60.0), 1);
        assert_eq!(lines("one   ", 30.0), 1, "spaces hang over");
        assert!(lines("averylongwordwithoutspaces", 60.0) > 1);
        assert_eq!(lines("anything", 0.0), 8, "one letter in each line");
        assert_eq!(
            lines("one (two) three", 40.0),
            3,
            "brackets stay with the word"
        );
    }

    #[test]
    fn a_line_limit_cuts_the_rest_off() {
        let font = font().line_height(20.0);
        let one = layout_text("one two three", &font, 40.0, Some(1));
        assert_eq!(one.size.height, 20.0);
        assert!(one.size.width > 40.0);
        assert_eq!(layout_text("a b c", &font, 10.0, Some(2)).size.height, 40.0);
    }

    #[test]
    fn letters_are_kerned_and_spaced() {
        let font = font();
        let width = |text: &str, font: Font| {
            let glyphs = layout_text(text, &font, f32::INFINITY, None).glyphs;
            glyphs[1].at.x - glyphs[0].at.x
        };
        assert!(width("AV", font) < width("AH", font));
        let spaced = width("AH", font.tracking(2.0));
        assert!((spaced - width("AH", font) - 2.0).abs() < 0.001);
    }

    #[test]
    fn the_caret_stops_at_each_letter() {
        let font = font();
        let line = |text| layout_editable(text, &font, f32::INFINITY, Some(1));
        // The last letter is an "e" with an accent of its own.
        let (layout, stops) = line("fi e\u{301}");
        let places = Vec::from_iter(stops.iter().map(|stop| stop.at));
        assert_eq!(places, [0, 1, 2, 3, 6]);
        assert!(stops.is_sorted_by(|a, b| a.x < b.x));
        assert_eq!(stops[4].x.ceil(), layout.size.width);
        let start = Stop {
            at: 0,
            x: 0.0,
            line: 0,
        };
        assert_eq!(line("").1, [start]);
    }

    #[test]
    fn the_caret_goes_to_every_line() {
        let text = "one two\n\nab";
        let (_, stops) = layout_editable(text, &font(), 40.0, None);
        let places = Vec::from_iter(stops.iter().map(|stop| (stop.at, stop.line)));
        let first = (0..4).map(|at| (at, 0));
        let second = (4..8).map(|at| (at, 1));
        let expected = first
            .chain(second)
            .chain([(8, 2), (9, 3), (10, 3), (11, 3)]);
        assert_eq!(places, Vec::from_iter(expected));
        assert_eq!((stops[4].x, stops[8].x, stops[9].x), (0.0, 0.0, 0.0));
    }

    #[test]
    fn scripts_are_shaped_apart() {
        let text = "ab नमस्ते, ok";
        let runs = runs(text, |_, _| 0);
        let parts = Vec::from_iter(runs.iter().map(|(_, range)| &text[range.clone()]));
        assert_eq!(parts, ["ab ", "नमस्ते, ", "ok"]);
    }
}
