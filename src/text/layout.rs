//! Placing the glyphs of a text in lines.

use std::cell::OnceCell;
use std::ops::Range;

use harfrust::unicode::script;
use harfrust::{Direction, GlyphInfo, GlyphPosition, Script};
use unicode_bidi::Level;
use unicode_linebreak::linebreaks;
use unicode_segmentation::UnicodeSegmentation;

use super::Font;
use super::direction::Directions;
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
    /// Whether the first paragraph starts on the right.
    pub right_to_left: bool,
}

impl TextLayout {
    /// How far to move it to the right to start at its side of a wider area.
    pub fn indent(&self, width: f32) -> f32 {
        if self.right_to_left {
            (width - self.size.width).max(0.0)
        } else {
            0.0
        }
    }
}

/// A glyph before its line is known.
#[derive(Clone, Copy)]
struct Shaped {
    face: usize,
    id: u32,
    /// The byte its characters start at.
    start: usize,
    level: Level,
    /// Its sides, from the start of the paragraph.
    left: f32,
    right: f32,
    /// Where it is drawn, from its left side.
    offset: Point,
}

/// Breaks `text` into lines no wider than `max_width`. Newlines always break.
/// A single-line limit turns wrapping off, so the line keeps its full width.
pub fn layout_text(
    text: &str,
    font: &Font,
    max_width: f32,
    max_lines: Option<usize>,
) -> TextLayout {
    FONTS.with_borrow_mut(|fonts| fonts.layout(text, font, max_width, max_lines, None))
}

/// A place for the caret, at the start of each letter and the end of the text.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stop {
    /// The byte before which it is.
    pub at: usize,
    pub x: f32,
    /// The other side of the letter, to the left if it is written that way.
    pub end: f32,
    pub line: usize,
    /// Whether the paragraph starts on the right.
    pub right_to_left: bool,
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
    let layout = FONTS
        .with_borrow_mut(|fonts| fonts.layout(text, font, max_width, max_lines, Some(&mut stops)));
    (layout, stops)
}

/// Some glyphs of a paragraph that are in one line.
struct Line<'a> {
    paragraph: &'a str,
    /// Where the paragraph starts in the text.
    start: usize,
    right_to_left: bool,
    /// From left to right.
    glyphs: &'a [Shaped],
    /// Where the line starts and ends in the paragraph.
    range: Range<usize>,
}

/// The bytes that one or more glyphs stand for, and where they are.
struct Cluster {
    start: usize,
    left: f32,
    right: f32,
    level: Level,
}

impl Line<'_> {
    /// Its left side, from where its glyphs are counted, and its width. Spaces at
    /// the end of a wrapped line hang over.
    fn extent(&self) -> (f32, f32) {
        let wrapped = self.range.end < self.paragraph.len();
        let counts = |s: &&Shaped| !wrapped || !starts_with_space(&self.paragraph[s.start..]);
        let mut glyphs = self.glyphs.iter();
        let (first, last) = if self.right_to_left {
            (glyphs.find(counts), self.glyphs.last())
        } else {
            (self.glyphs.first(), glyphs.rfind(counts))
        };
        let left = first.or(self.glyphs.last()).map_or(0.0, |s| s.left);
        (left, last.map_or(0.0, |s| s.right - left).max(0.0))
    }

    /// The clusters in the order of the text, each up to the next one. They are
    /// counted from `left`.
    fn clusters(&self, left: f32) -> Vec<Cluster> {
        let mut clusters: Vec<Cluster> = Vec::new();
        for glyph in self.glyphs {
            let (left, right) = (glyph.left - left, glyph.right - left);
            match clusters.last_mut() {
                Some(last) if last.start == glyph.start => last.right = right,
                last => {
                    if let Some(last) = last {
                        last.right = left;
                    }
                    let (start, level) = (glyph.start, glyph.level);
                    clusters.push(Cluster {
                        start,
                        left,
                        right,
                        level,
                    });
                }
            }
        }
        clusters
    }

    fn add_stops(&self, index: usize, left: f32, stops: &mut Vec<Stop>) {
        let mut clusters = self.clusters(left);
        let end = if self.right_to_left {
            clusters.first().map_or(0.0, |c| c.left)
        } else {
            clusters.last().map_or(0.0, |c| c.right)
        };
        clusters.sort_by_key(|c| c.start);
        let mut push = |at: usize, x: f32, end: f32| {
            stops.push(Stop {
                at: self.start + at,
                x,
                end,
                line: index,
                right_to_left: self.right_to_left,
            });
        };
        let letters = self.paragraph[self.range.clone()].grapheme_indices(true);
        for (at, letter) in letters {
            let at = self.range.start + at;
            let next = clusters.partition_point(|c| c.start <= at);
            let Some(cluster) = next.checked_sub(1).and_then(|i| clusters.get(i)) else {
                push(at, 0.0, 0.0);
                continue;
            };
            // Letters drawn as one glyph share its width.
            let after = clusters.get(next).map_or(self.range.end, |c| c.start);
            let side = |at: usize| {
                let bytes = (after - cluster.start).max(1) as f32;
                let share = ((at - cluster.start) as f32 / bytes).min(1.0);
                let width = (cluster.right - cluster.left) * share;
                if cluster.level.is_rtl() {
                    cluster.right - width
                } else {
                    cluster.left + width
                }
            };
            push(at, side(at), side(at + letter.len()));
        }
        if self.range.end == self.paragraph.len() {
            push(self.range.end, end, end);
        }
    }
}

/// Puts the glyphs of a line in order from left to right.
fn reorder(line: &[Shaped], order: &[usize], tracking: f32) -> Vec<Shaped> {
    let mut pen = 0.0;
    let mut cluster = None;
    let place = |&i: &usize| {
        let glyph = line[i];
        if cluster
            .replace(glyph.start)
            .is_some_and(|c| c != glyph.start)
        {
            pen += tracking;
        }
        let left = pen;
        pen += glyph.right - glyph.left;
        let right = pen;
        Shaped {
            left,
            right,
            ..glyph
        }
    };
    order.iter().map(place).collect()
}

/// The lines laid out so far.
struct Lines<'a> {
    layout: TextLayout,
    stops: Option<&'a mut Vec<Stop>>,
    /// Those that start on the right, to be moved there.
    indented: Vec<Indented>,
    count: usize,
    height: f32,
    /// The distance from the top of a line.
    baseline: f32,
}

struct Indented {
    index: usize,
    glyphs: Range<usize>,
    width: f32,
}

impl Lines<'_> {
    fn add(&mut self, line: &Line<'_>) {
        let (left, width) = line.extent();
        let layout = &mut self.layout;
        layout.size.width = layout.size.width.max(width);
        let first = layout.glyphs.len();
        let y = self.baseline + self.count as f32 * self.height;
        layout.glyphs.extend(line.glyphs.iter().map(|s| Glyph {
            face: s.face,
            id: s.id,
            at: s.offset + Point::new(s.left - left, y),
        }));
        if line.right_to_left {
            self.indented.push(Indented {
                index: self.count,
                glyphs: first..layout.glyphs.len(),
                width,
            });
        }
        if let Some(stops) = &mut self.stops {
            line.add_stops(self.count, left, stops);
        }
        self.count += 1;
    }

    fn finish(self) -> TextLayout {
        let mut layout = self.layout;
        layout.size.width = layout.size.width.ceil();
        layout.size.height = self.count as f32 * self.height;
        let stops = self.stops.map(Vec::as_mut_slice).unwrap_or_default();
        for line in self.indented {
            let indent = layout.size.width - line.width;
            for glyph in &mut layout.glyphs[line.glyphs] {
                glyph.at.x += indent;
            }
            for stop in stops.iter_mut().filter(|stop| stop.line == line.index) {
                stop.x += indent;
                stop.end += indent;
            }
        }
        layout
    }
}

impl Fonts {
    fn layout(
        &mut self,
        text: &str,
        font: &Font,
        max_width: f32,
        max_lines: Option<usize>,
        stops: Option<&mut Vec<Stop>>,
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
        let max_width = match max_lines {
            Some(1) => f32::INFINITY,
            _ => max_width.max(1.0),
        };
        let max_lines = max_lines.map_or(usize::MAX, |n| n.max(1));

        let mut lines = Lines {
            layout: TextLayout {
                font_size: font.size,
                capitals: baseline - to_pixel(metrics.capital * font.size)..baseline,
                ..TextLayout::default()
            },
            stops,
            indented: Vec::new(),
            count: 0,
            height,
            baseline,
        };
        let mut start = 0;
        for paragraph in text.split('\n') {
            let directions = Directions::of(paragraph);
            let right_to_left = directions.is_right_to_left();
            lines.layout.right_to_left |= start == 0 && right_to_left;
            let shaped = self.shape(paragraph, &directions, font, face);
            // Most texts fit into one line and never ask for these.
            let places = OnceCell::new();
            let may_break = |at: usize| {
                let all = || Vec::from_iter(linebreaks(paragraph).map(|(at, _)| at));
                places.get_or_init(all).binary_search(&at).is_ok()
            };
            let mut rest = &shaped[..];
            while lines.count < max_lines {
                let count = fitting(paragraph, rest, max_width, may_break);
                let (line, after) = rest.split_at(count);
                let byte = |glyphs: &[Shaped], other| glyphs.first().map_or(other, |s| s.start);
                let range = byte(line, 0)..byte(after, paragraph.len());
                let order = directions.order(range.clone(), line.iter().map(|s| s.start));
                let reordered = order.map(|order| reorder(line, &order, font.tracking));
                lines.add(&Line {
                    paragraph,
                    start,
                    right_to_left,
                    glyphs: reordered.as_deref().unwrap_or(line),
                    range,
                });
                rest = after;
                if rest.is_empty() {
                    break;
                }
            }
            start += paragraph.len() + 1;
        }
        lines.finish()
    }

    /// The glyphs of a paragraph in one line, in the order of the text.
    fn shape(
        &mut self,
        text: &str,
        directions: &Directions<'_>,
        font: &Font,
        first: usize,
    ) -> Vec<Shaped> {
        let mut shaped = Vec::with_capacity(text.len());
        let mut pen = 0.0;
        let mut buffer = self.shaping.take().unwrap_or_default();
        let face_for = |c, before| self.face_for(c, first, before);
        for Run { face, level, range } in runs(text, directions, face_for) {
            buffer.clear();
            buffer.push_str(&text[range.clone()]);
            buffer.set_direction(if level.is_rtl() {
                Direction::RightToLeft
            } else {
                Direction::LeftToRight
            });
            let face_index = face;
            let face = &mut self.faces[face];
            face.shape(&mut buffer);
            let unit = font.size / face.units_per_em;
            let glyphs = buffer.glyph_infos().iter().zip(buffer.glyph_positions());
            let mut cluster = None;
            let mut add = |(info, position): (&GlyphInfo, &GlyphPosition)| {
                if cluster.replace(info.cluster) != Some(info.cluster) && !shaped.is_empty() {
                    pen += font.tracking;
                }
                let left = pen;
                pen += position.x_advance as f32 * unit;
                shaped.push(Shaped {
                    face: face_index,
                    id: info.glyph_id,
                    start: range.start + info.cluster as usize,
                    level,
                    left,
                    right: pen,
                    offset: Point::new(position.x_offset as f32, -position.y_offset as f32) * unit,
                });
            };
            // They come from left to right.
            if level.is_rtl() {
                glyphs.rev().for_each(&mut add);
            } else {
                glyphs.for_each(&mut add);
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

/// Characters that are shaped together.
struct Run {
    face: usize,
    level: Level,
    range: Range<usize>,
}

/// Splits text where the face, the script or the direction changes.
fn runs(
    text: &str,
    directions: &Directions<'_>,
    face_for: impl Fn(char, Option<usize>) -> usize,
) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let mut of_run = Script::COMMON;
    for (start, character) in text.char_indices() {
        let end = start + character.len_utf8();
        let script = script(character.into());
        let last = runs.last_mut();
        // Marks and joiners belong to the character before.
        if script == Script::INHERITED
            && let Some(run) = last
        {
            run.range.end = end;
            continue;
        }
        let face = face_for(character, last.as_ref().map(|run| run.face));
        let level = directions.level(start);
        let common = [Script::COMMON, Script::INHERITED];
        let fits = script == of_run || common.contains(&script) || common.contains(&of_run);
        match last {
            Some(run) if (run.face, run.level) == (face, level) && fits => run.range.end = end,
            _ => {
                let range = start..end;
                runs.push(Run { face, level, range });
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
    let limit = first.left + max_width;
    if glyphs.last().is_some_and(|last| last.right <= limit) {
        return glyphs.len();
    }
    let mut place = None;
    for (i, glyph) in glyphs.iter().enumerate() {
        // Glyphs made of the same characters stay together.
        let is_new = i > 0 && glyphs[i - 1].start != glyph.start;
        if is_new && may_break(glyph.start) {
            place = Some(i);
        }
        if glyph.right > limit && !starts_with_space(&text[glyph.start..]) {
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
        assert_eq!(line("").1, [Stop::default()]);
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
    fn hebrew_goes_to_the_left() {
        let font = font();
        // Three letters, a number and "ab".
        let text = "אבג 12 ab";
        let (layout, stops) = layout_editable(text, &font, f32::INFINITY, None);
        assert!(layout.right_to_left);
        let at = |byte: usize| *stops.iter().find(|stop| stop.at == byte).expect("a letter");
        assert_eq!(at(0).x, layout.size.width);
        assert!(at(0).x > at(2).x && at(2).x > at(4).x);
        assert_eq!(at(0).end, at(2).x);
        // Numbers and Latin letters keep their order.
        assert!(at(7).x < at(8).x && at(8).x < at(6).x);
        assert!(at(10).x < at(11).x && at(11).x < at(7).x);
        assert!(layout.glyphs.is_sorted_by(|a, b| a.at.x <= b.at.x));
        assert_eq!(layout.indent(layout.size.width + 10.0), 10.0);
    }

    #[test]
    fn hebrew_lines_start_on_the_right() {
        let font = font();
        let (layout, stops) = layout_editable("אבג אב\nab", &font, 40.0, None);
        let starts = Vec::from_iter(stops.iter().filter(|s| [0, 7, 12].contains(&s.at)));
        let width = layout.size.width;
        assert_eq!([starts[0].x, starts[1].x], [width; 2]);
        assert_eq!((starts[2].x, starts[2].line), (0.0, 2));
        assert!(width <= 40.0);
    }

    #[test]
    fn scripts_are_shaped_apart() {
        let text = "ab नमस्ते, ok";
        let runs = runs(text, &Directions::of(text), |_, _| 0);
        let parts = Vec::from_iter(runs.iter().map(|run| &text[run.range.clone()]));
        assert_eq!(parts, ["ab ", "नमस्ते, ", "ok"]);
    }
}
