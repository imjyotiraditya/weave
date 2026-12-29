//! The directions a paragraph is written in.

use std::ops::Range;

use unicode_bidi::{Level, ParagraphBidiInfo};

/// Holds nothing for text that only goes from left to right.
pub struct Directions<'a>(Option<ParagraphBidiInfo<'a>>);

impl<'a> Directions<'a> {
    pub fn of(paragraph: &'a str) -> Self {
        // Hebrew comes first of all that goes the other way. In UTF-8 it starts
        // with this byte.
        let may_turn = paragraph.bytes().any(|byte| byte >= 0xd6);
        let info = may_turn.then(|| ParagraphBidiInfo::new(paragraph, None));
        Self(info.filter(ParagraphBidiInfo::has_rtl))
    }

    /// Whether the paragraph as a whole starts on the right.
    pub fn is_right_to_left(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|info| info.paragraph_level.is_rtl())
    }

    /// How deep the character at a byte is nested; odd levels go to the left.
    pub fn level(&self, at: usize) -> Level {
        self.0.as_ref().map_or(Level::ltr(), |info| info.levels[at])
    }

    /// The order from left to right of the parts of a line that start at these
    /// bytes, or `None` if they are in order.
    pub fn order(
        &self,
        line: Range<usize>,
        starts: impl Iterator<Item = usize>,
    ) -> Option<Vec<usize>> {
        let levels = self.0.as_ref()?.reordered_levels(line);
        let levels = Vec::from_iter(starts.map(|start| levels[start]));
        Some(ParagraphBidiInfo::reorder_visual(&levels))
    }
}
