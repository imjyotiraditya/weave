//! Editing text: the caret, what is selected and what can be undone.

use std::ops::Range;

use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

/// The most steps that can be undone.
const MOST_STEPS: usize = 100;

/// Where the caret goes, or up to where text is deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Back,
    Forward,
    WordBack,
    WordForward,
    Start,
    End,
}

/// Text with a caret. Positions are bytes, always between two characters as a
/// reader sees them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    /// The end of the selection that stays when it is extended.
    pub anchor: usize,
    pub caret: usize,
}

impl Line {
    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    pub fn selected(&self) -> &str {
        &self.text[self.selection()]
    }

    /// The bytes before the caret, of which there are up to `most`.
    pub fn before_caret(&self, most: usize) -> Range<usize> {
        self.text
            .ceil_char_boundary(self.caret.saturating_sub(most))..self.caret
    }

    fn target(&self, motion: Motion) -> usize {
        let (text, at) = (&self.text[..], self.caret);
        let mut cursor = GraphemeCursor::new(at, text.len(), true);
        match motion {
            Motion::Back => cursor.prev_boundary(text, 0).ok().flatten().unwrap_or(0),
            Motion::Forward => {
                let next = cursor.next_boundary(text, 0).ok().flatten();
                next.unwrap_or(text.len())
            }
            Motion::WordBack => {
                let mut words = text[..at].unicode_word_indices();
                words.next_back().map_or(0, |(start, _)| start)
            }
            Motion::WordForward => {
                let mut words = text[at..].unicode_word_indices();
                words
                    .next()
                    .map_or(text.len(), |(i, word)| at + i + word.len())
            }
            Motion::Start => 0,
            Motion::End => text.len(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Typing,
    Deleting,
    Other,
}

/// A [`Line`] and its history.
#[derive(Debug, Default)]
pub struct Editor {
    line: Line,
    undo: Vec<Line>,
    redo: Vec<Line>,
    /// The latest change, while the next one of its kind belongs to it.
    open: Option<Change>,
}

impl Editor {
    pub fn line(&self) -> &Line {
        &self.line
    }

    /// Replaces the text from outside, which cannot be undone. The caret stays
    /// at the end or where it is.
    pub fn set_text(&mut self, text: String) {
        let caret = if self.line.caret == self.line.text.len() {
            text.len()
        } else {
            boundary(&text, self.line.caret)
        };
        *self = Self {
            line: Line {
                text,
                anchor: caret,
                caret,
            },
            ..Self::default()
        };
    }

    /// Moves the caret; the selection ends there or is extended to it.
    pub fn go(&mut self, motion: Motion, extend: bool) {
        let selection = self.line.selection();
        let to = match motion {
            // Leaves a selection at its side.
            Motion::Back if !extend && !selection.is_empty() => selection.start,
            Motion::Forward if !extend && !selection.is_empty() => selection.end,
            _ => self.line.target(motion),
        };
        self.place(to, extend);
    }

    /// Puts the caret at a byte, or the closest place before it.
    pub fn place(&mut self, at: usize, extend: bool) {
        self.open = None;
        self.line.caret = boundary(&self.line.text, at);
        if !extend {
            self.line.anchor = self.line.caret;
        }
    }

    pub fn select_all(&mut self) {
        self.place(0, false);
        self.place(self.line.text.len(), true);
    }

    /// Selects the word at a byte, or whatever is between two words.
    pub fn select_word(&mut self, at: usize) {
        let mut parts = self.line.text.split_word_bound_indices();
        let Some((start, part)) = parts.find(|(start, part)| at < start + part.len()) else {
            return self.place(self.line.text.len(), false);
        };
        let end = start + part.len();
        self.place(start, false);
        self.place(end, true);
    }

    /// Writes `text` in place of what is selected, without its control
    /// characters and no further than `limit` letters in all. Without
    /// `multiline`, spaces replace the ends of lines.
    pub fn insert(&mut self, text: &str, limit: usize, multiline: bool) {
        let kept = self.line.text.graphemes(true).count();
        let replaced = self.line.selected().graphemes(true).count();
        let room = limit.saturating_sub(kept - replaced);
        let clean: String = text
            .chars()
            .map(|c| match c {
                '\n' if !multiline => ' ',
                '\t' => ' ',
                c => c,
            })
            .filter(|&c| c == '\n' || !c.is_control())
            .collect();
        let end = clean.grapheme_indices(true).nth(room);
        let clean = &clean[..end.map_or(clean.len(), |(end, _)| end)];
        if clean.is_empty() {
            return;
        }
        let one = clean.graphemes(true).count() == 1;
        let change = if one { Change::Typing } else { Change::Other };
        self.replace(self.line.selection(), clean, change);
        // Each word is a step of its own.
        if matches!(clean, " " | "\n") {
            self.open = None;
        }
    }

    /// Deletes what is selected, or up to where `motion` leads.
    pub fn delete(&mut self, motion: Motion) {
        let mut range = self.line.selection();
        if range.is_empty() {
            let to = self.line.target(motion);
            range = to.min(self.line.caret)..to.max(self.line.caret);
        }
        if !range.is_empty() {
            self.replace(range, "", Change::Deleting);
        }
    }

    pub fn delete_selected(&mut self) {
        if !self.line.selection().is_empty() {
            self.delete(Motion::Back);
        }
    }

    /// Deletes the bytes `range`, and what remains of the characters they are in.
    pub fn delete_range(&mut self, range: Range<usize>) {
        self.place(range.start, false);
        self.place(range.end, true);
        self.delete_selected();
    }

    fn replace(&mut self, range: Range<usize>, with: &str, change: Change) {
        if self.open != Some(change) || change == Change::Other {
            if self.undo.len() == MOST_STEPS {
                self.undo.remove(0);
            }
            self.undo.push(self.line.clone());
        }
        self.redo.clear();
        self.open = Some(change);
        let end = range.start + with.len();
        self.line.text.replace_range(range, with);
        // An accent joins the letter before it.
        let end = boundary_after(&self.line.text, end);
        (self.line.anchor, self.line.caret) = (end, end);
    }

    pub fn undo(&mut self) {
        if let Some(line) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.line, line));
            self.open = None;
        }
    }

    pub fn redo(&mut self) {
        if let Some(line) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.line, line));
            self.open = None;
        }
    }
}

/// The last place between two characters up to `at`.
fn boundary(text: &str, at: usize) -> usize {
    let mut places = text.grapheme_indices(true).map(|(start, _)| start);
    if at >= text.len() {
        return text.len();
    }
    places.rfind(|&start| start <= at).unwrap_or(0)
}

fn boundary_after(text: &str, at: usize) -> usize {
    let mut places = text.grapheme_indices(true).map(|(start, _)| start);
    places.find(|&start| start >= at).unwrap_or(text.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANY: usize = usize::MAX;

    fn editor(text: &str) -> Editor {
        let mut editor = Editor::default();
        editor.set_text(text.into());
        editor
    }

    fn state(editor: &Editor) -> (&str, Range<usize>) {
        (&editor.line.text, editor.line.selection())
    }

    #[test]
    fn input_methods_know_and_delete_parts() {
        let mut e = editor("नमस्ते");
        e.place(6, false);
        assert_eq!(e.line().before_caret(100), 0..6);
        assert_eq!(e.line().before_caret(4), 3..6);
        e.delete_range(3..6);
        assert_eq!(state(&e), ("नस्ते", 3..3));
        e.delete_range(3..100);
        assert_eq!(state(&e), ("न", 3..3));
    }

    #[test]
    fn letters_of_several_code_points_stay_whole() {
        // An accent of its own, a family and a syllable of Devanagari.
        let mut e = editor("e\u{301}👨‍👩‍👧नि");
        for left in ["e\u{301}👨‍👩‍👧", "e\u{301}", "", ""] {
            e.delete(Motion::Back);
            assert_eq!(state(&e), (left, left.len()..left.len()));
        }
        e.insert("e", ANY, false);
        e.insert("\u{301}", ANY, false);
        e.place(1, false);
        assert_eq!(e.line.caret, 0, "not inside a letter");
    }

    #[test]
    fn words_are_moved_over_selected_and_deleted() {
        let mut e = editor("one, two  three");
        e.go(Motion::WordBack, false);
        assert_eq!(e.line.caret, 10);
        e.go(Motion::WordBack, true);
        assert_eq!(e.line.selected(), "two  ");
        e.go(Motion::Back, false);
        assert_eq!(state(&e).1, 5..5);
        e.delete(Motion::WordForward);
        assert_eq!(e.line.text, "one,   three");
        e.select_word(1);
        assert_eq!(e.line.selected(), "one");
        e.select_word(99);
        assert_eq!(state(&e).1, 12..12);
    }

    #[test]
    fn typing_replaces_the_selection_and_keeps_the_limit() {
        let mut e = editor("abc");
        e.select_all();
        e.insert("x\ny\u{7}", ANY, false);
        assert_eq!(state(&e), ("x y", 3..3));
        e.delete(Motion::Back);
        e.insert("a\r\nb", ANY, true);
        assert_eq!(e.line.text, "x a\nb");
        e.undo();
        e.undo();
        e.insert("12345", 5, false);
        assert_eq!(e.line.text, "x y12");
        e.insert("6", 5, false);
        assert_eq!(e.line.text, "x y12");
        e.go(Motion::Back, true);
        e.insert("6", 5, false);
        assert_eq!(e.line.text, "x y16");
        e.insert("6", 0, false);
        assert_eq!(e.line.text, "x y16");
    }

    #[test]
    fn a_step_back_is_a_word() {
        let mut e = Editor::default();
        for c in ["a", "b", " ", "c", "d"] {
            e.insert(c, ANY, false);
        }
        e.delete(Motion::Back);
        let mut texts = Vec::new();
        for _ in 0..4 {
            e.undo();
            texts.push(e.line.text.clone());
        }
        assert_eq!(texts, ["ab cd", "ab ", "", ""]);
        for _ in 0..4 {
            e.redo();
        }
        assert_eq!(e.line.text, "ab c");
        e.undo();
        e.insert("!", ANY, false);
        e.redo();
        assert_eq!(e.line.text, "ab cd!");
    }
}
