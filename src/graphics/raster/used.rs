//! Which parts of a buffer hold more than the background, so that the rest is
//! not filled with it again.

use std::collections::VecDeque;
use std::ops::Range;

/// Buffers remembered; window systems keep at most this many.
const MAX_BUFFERS: usize = 4;

/// One bit for each part of each row of a buffer, set if anything may have been
/// drawn there since it was last filled with the background.
#[derive(Default)]
pub(crate) struct Used {
    size: [u32; 2],
    background: u32,
    rows: Vec<u64>,
    /// A part is two to the power of this many pixels wide.
    shift: u32,
}

impl Used {
    /// Marks everything if this is about another size or background.
    pub fn prepare(&mut self, size: [u32; 2], background: u32) {
        if (self.size, self.background) == (size, background) {
            return;
        }
        let [width, height] = size;
        self.rows.clear();
        self.rows.resize(height as usize, u64::MAX);
        self.shift = width.div_ceil(u64::BITS).next_power_of_two().ilog2();
        (self.size, self.background) = (size, background);
    }

    /// The parts that pixels from `x.start` to `x.end` are in.
    fn parts(&self, x: &Range<i64>) -> u64 {
        if x.is_empty() {
            return 0;
        }
        let (first, last) = (x.start >> self.shift, (x.end - 1) >> self.shift);
        (u64::MAX << first) & (u64::MAX >> (63 - last))
    }

    pub fn mark(&mut self, y: i64, x: &Range<i64>) {
        let parts = self.parts(x);
        self.rows[y as usize] |= parts;
    }

    /// Fills the marked parts of a row between two places with the background.
    /// `pixels` is the whole row.
    pub fn clear(&mut self, y: i64, x: &Range<i64>, pixels: &mut [u32]) {
        let within = self.parts(x);
        let mut left = self.rows[y as usize] & within;
        while left != 0 {
            let first = left.trailing_zeros();
            let count = (left >> first).trailing_ones();
            let start = (i64::from(first) << self.shift).max(x.start);
            let end = (i64::from(first + count) << self.shift).min(x.end);
            pixels[start as usize..end as usize].fill(self.background);
            left &= !(u64::MAX >> (u64::BITS - count) << first);
        }
        // What else is in the parts at both ends stays.
        let part = 1 << self.shift;
        let start = (x.start + part - 1) >> self.shift << self.shift;
        let end = match x.end {
            end if end == i64::from(self.size[0]) => end,
            end => end >> self.shift << self.shift,
        };
        self.rows[y as usize] &= !self.parts(&(start..end));
    }
}

/// What is known about the buffers of the last frames, newest first.
#[derive(Default)]
pub(crate) struct UsedHistory(VecDeque<Used>);

impl UsedHistory {
    /// Takes what is known about the buffer drawn `age` frames ago, where 0
    /// stands for one with unknown content.
    pub fn take(&mut self, age: u32) -> Used {
        let index = (age as usize).checked_sub(1);
        let used = index.and_then(|i| self.0.get_mut(i));
        used.map(std::mem::take).unwrap_or_default()
    }

    /// Records the buffer of a new frame.
    pub fn add(&mut self, used: Used) {
        self.0.truncate(MAX_BUFFERS - 1);
        self.0.push_front(used);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_drawn_is_filled_again() {
        // Parts of two pixels, and a last one of a single pixel.
        const WIDTH: u32 = 127;
        let mut used = Used::default();
        used.prepare([WIDTH, 1], 7);
        let mut row = [0; WIDTH as usize];
        used.clear(0, &(0..127), &mut row);
        assert_eq!(row, [7; WIDTH as usize]);

        // Not marked, so it stays.
        row.fill(1);
        used.mark(0, &(3..6));
        used.mark(0, &(126..127));
        used.clear(0, &(5..127), &mut row);
        let filled = |row: &[u32]| Vec::from_iter((0..row.len()).filter(|&x| row[x] == 7));
        assert_eq!(filled(&row), [5, 126]);
        // The part it began in is still marked.
        used.clear(0, &(0..127), &mut row);
        assert_eq!(filled(&row), [2, 3, 4, 5, 126]);
        row.fill(1);
        used.clear(0, &(0..127), &mut row);
        assert_eq!(filled(&row), []);

        used.prepare([WIDTH, 1], 8);
        used.clear(0, &(0..127), &mut row);
        assert_eq!(row, [8; WIDTH as usize]);
    }

    #[test]
    fn a_buffer_is_found_by_its_age() {
        let about = |background| Used {
            background,
            ..Used::default()
        };
        let mut history = UsedHistory::default();
        (1..=5).for_each(|n| history.add(about(n)));
        assert_eq!(history.take(0).background, 0);
        assert_eq!(history.take(5).background, 0, "too old");
        let used = history.take(3);
        assert_eq!(used.background, 3);
        history.add(used);
        assert_eq!(
            [1, 2, 3, 4].map(|age| history.take(age).background),
            [3, 5, 4, 0]
        );
    }
}
