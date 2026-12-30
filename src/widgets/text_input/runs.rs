//! The text of a field as screen readers need to know it.

use std::mem;

use unicode_segmentation::UnicodeSegmentation;

use super::field::{Field, MASK};
use crate::geometry::Rect;

/// The most letters in a run, and bytes in a letter, that can be told.
const MOST: usize = u8::MAX as usize;

/// A line of the text, or a part of one that is too long.
#[derive(Default)]
pub struct Run {
    pub text: String,
    /// The bytes that each letter takes in `text`.
    pub lengths: Vec<u8>,
    /// The letters that a word starts at.
    pub words: Vec<u8>,
    /// Relative to the field.
    pub area: Rect,
    /// The left and the right side of each letter.
    pub sides: Vec<[f32; 2]>,
    pub right_to_left: bool,
    /// The next run is in the same line.
    pub continues: bool,
    /// The byte of what is shown that it starts at.
    start: usize,
    /// The same for each letter.
    starts: Vec<usize>,
}

impl Field {
    /// The text from its start to its end. There is always a run unless the
    /// text could not be laid out.
    pub fn runs(&self) -> Vec<Run> {
        let shown = self.shown();
        let words = shown.unicode_word_indices().map(|(at, _)| at);
        let words = Vec::from_iter(words.filter(|_| !self.secret));
        let mut ends = self.stops.iter().skip(1).map(|stop| stop.at);
        let mut runs = Vec::new();
        for line in self.stops.chunk_by(|a, b| a.line == b.line) {
            let x = line[0].x - self.scrolled;
            let y = line[0].line as f32 * self.line_height;
            let new_run = |start| Run {
                area: Rect::new(x, y, 0.0, self.line_height),
                right_to_left: line[0].right_to_left,
                start,
                ..Run::default()
            };
            let mut run = new_run(line[0].at);
            for stop in line {
                // The last place is behind the text.
                let end = ends.next().unwrap_or(stop.at);
                let sides = [stop.x.min(stop.end), stop.x.max(stop.end)];
                let sides = sides.map(|x| x - self.scrolled);
                let mut at = stop.at;
                while at < end {
                    if run.lengths.len() == MOST {
                        run.continues = true;
                        runs.push(mem::replace(&mut run, new_run(at)));
                    }
                    let next = if self.secret {
                        end
                    } else {
                        shown.floor_char_boundary(end.min(at + MOST))
                    };
                    if words.binary_search(&at).is_ok() {
                        run.words.push(run.lengths.len() as u8);
                    }
                    let letter = if self.secret { MASK } else { &shown[at..next] };
                    run.text += letter;
                    run.lengths.push(letter.len() as u8);
                    run.sides.push(sides);
                    run.starts.push(at);
                    at = next;
                }
            }
            runs.push(run);
        }
        for run in &mut runs {
            let left = run.sides.iter().map(|side| side[0]).reduce(f32::min);
            let right = run.sides.iter().map(|side| side[1]).reduce(f32::max);
            if let (Some(left), Some(right)) = (left, right) {
                run.area.origin.x = left;
                run.area.size.width = right - left;
            }
        }
        runs
    }

    /// Where the selection starts and where the caret is, each as a run and a
    /// letter in it.
    pub fn told_selection(&self, runs: &[Run]) -> [[usize; 2]; 2] {
        let caret = self.shown_caret();
        // Nothing is selected while text is composed.
        let selected = self.preedit.text.is_empty();
        [if selected { self.line.anchor } else { caret }, caret].map(|at| {
            let after = runs.partition_point(|run| run.start <= at);
            let run = after.saturating_sub(1);
            let letter = |run: &Run| run.starts.partition_point(|&start| start < at);
            [run, runs.get(run).map_or(0, letter)]
        })
    }

    /// The byte of the text that a letter of a run starts at, or at which the
    /// run ends.
    pub fn byte_of(&self, runs: &[Run], [run, letter]: [usize; 2]) -> Option<usize> {
        let starts = &runs.get(run)?.starts;
        let end = || runs.get(run + 1).map(|next| next.start);
        let at = starts.get(letter).copied().or_else(end);
        Some(at.map_or(self.line.text.len(), |at| self.typed(at)))
    }
}
