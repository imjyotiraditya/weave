//! The part of the window that changed, as a few rectangles.

use std::collections::VecDeque;

use crate::geometry::Rect;

/// Most rectangles kept; beyond it the closest two are merged.
const MAX_RECTS: usize = 8;
/// Unchanged area, in square pixels, worth repainting to save a separate pass:
/// every rectangle repeats the draw calls of whatever it touches.
const SLACK: f32 = 16_384.0;
/// Frames of damage remembered; window systems keep at most this many buffers.
const MAX_AGE: usize = 4;

/// A set of rectangles covering everything added to it.
///
/// Changes that are far apart stay separate, so the area between them is not
/// repainted. Rectangles that overlap or nearly touch are merged.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Region {
    /// One more than are kept, for the moment before two are merged.
    rects: [Rect; MAX_RECTS + 1],
    len: usize,
}

/// Whether splitting `rect` further would save nothing.
pub(crate) fn is_small(rect: &Rect) -> bool {
    rect.area() <= SLACK
}

/// Area a merged rectangle covers beyond the two it replaces.
fn waste(a: &Rect, b: &Rect) -> f32 {
    a.union(b).area() - a.area() - b.area()
}

impl Region {
    /// All of a window of this size.
    pub fn of_window(size: [u32; 2]) -> Self {
        let [width, height] = size.map(|side| side as f32);
        Rect::new(0.0, 0.0, width, height).into()
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn rects(&self) -> &[Rect] {
        &self.rects[..self.len]
    }

    /// Whether it is all of a window of this size.
    pub fn covers_window(&self, size: [u32; 2]) -> bool {
        let window = Self::of_window(size);
        self.rects().iter().any(|r| r.covers(&window.rects[0]))
    }

    /// Whether it is at least half of a window of this size.
    #[cfg(all(feature = "gpu", not(target_family = "wasm")))]
    pub fn is_most_of(&self, [width, height]: [u32; 2]) -> bool {
        2.0 * self.rects().iter().map(Rect::area).sum::<f32>() >= width as f32 * height as f32
    }

    /// Removes a rectangle and puts the last one in its place.
    fn take(&mut self, index: usize) -> Rect {
        self.len -= 1;
        self.rects.swap(index, self.len);
        self.rects[self.len]
    }

    pub fn add(&mut self, rect: Rect) {
        if rect.is_empty() || self.rects().iter().any(|r| r.covers(&rect)) {
            return;
        }
        let mut rect = rect;
        while let Some(i) = self.rects().iter().position(|r| waste(r, &rect) <= SLACK) {
            rect = rect.union(&self.take(i));
        }
        self.rects[self.len] = rect;
        self.len += 1;
        if self.len > MAX_RECTS {
            self.merge_closest();
        }
    }

    pub fn extend(&mut self, other: &Region) {
        other.rects().iter().for_each(|&r| self.add(r));
    }

    fn merge_closest(&mut self) {
        let n = self.len;
        let closest =
            (0..n)
                .flat_map(|i| (i + 1..n).map(move |j| (i, j)))
                .min_by(|&(a, b), &(c, d)| {
                    let cost = |i: usize, j: usize| waste(&self.rects[i], &self.rects[j]);
                    cost(a, b).total_cmp(&cost(c, d))
                });
        if let Some((i, j)) = closest {
            // `j` is the larger index, so removing it leaves `i` in place.
            let b = self.take(j);
            let a = self.take(i);
            self.add(a.union(&b));
        }
    }

    /// The region in whole physical pixels, clipped to a `viewport` in
    /// logical pixels. A fractional edge would leave a seam.
    pub fn to_pixels(self, scale: f32, viewport: Rect) -> Region {
        // Whole again after the division that made it logical.
        let window = viewport.scale(scale);
        let window = Rect::new(0.0, 0.0, window.width().round(), window.height().round());
        let mut out = Region::default();
        for rect in self.rects() {
            let rect = rect.scale(scale).round_out();
            rect.intersection(&window)
                .into_iter()
                .for_each(|r| out.add(r));
        }
        out
    }
}

impl From<Rect> for Region {
    fn from(rect: Rect) -> Self {
        let mut region = Self::default();
        region.add(rect);
        region
    }
}

/// The damage of the last frames, newest first.
#[derive(Default)]
pub(crate) struct History(VecDeque<Region>);

impl History {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Records the damage of a new frame. Returns what must be drawn to bring
    /// a buffer from `age` frames ago up to date, or `None` if that is
    /// everything: the content is undefined (age 0) or too old.
    pub fn stale(&mut self, damage: Region, age: u32) -> Option<Region> {
        let missed = (age as usize).checked_sub(1);
        let stale = missed.filter(|&n| n <= self.0.len()).map(|n| {
            let mut stale = damage;
            self.0.iter().take(n).for_each(|r| stale.extend(r));
            stale
        });
        self.0.truncate(MAX_AGE - 1);
        self.0.push_front(damage);
        stale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distant_changes_stay_separate() {
        let mut r = Region::from(Rect::new(0.0, 0.0, 50.0, 50.0));
        r.add(Rect::new(900.0, 600.0, 50.0, 50.0));
        assert_eq!(r.rects().len(), 2);
    }

    #[test]
    fn overlapping_changes_merge() {
        let mut r = Region::from(Rect::new(0.0, 0.0, 200.0, 200.0));
        r.add(Rect::new(10.0, 10.0, 20.0, 20.0));
        r.add(Rect::new(100.0, 0.0, 200.0, 200.0));
        assert_eq!(r.rects(), [Rect::new(0.0, 0.0, 300.0, 200.0)]);
    }

    #[test]
    fn the_number_of_rectangles_is_bounded() {
        let mut r = Region::default();
        for i in 0..40 {
            let i = i as f32;
            r.add(Rect::new(i * 300.0, (i * 7.0) % 5.0 * 400.0, 10.0, 10.0));
        }
        assert!(r.rects().len() <= MAX_RECTS);
        for i in 0..40 {
            let i = i as f32;
            let rect = Rect::new(i * 300.0, (i * 7.0) % 5.0 * 400.0, 10.0, 10.0);
            assert!(r.rects().iter().any(|o| o.covers(&rect)));
        }
    }

    #[test]
    fn an_old_buffer_needs_the_damage_it_missed() {
        let at = |x: f32| Region::from(Rect::new(x, 0.0, 200.0, 200.0));
        let lefts =
            |r: Option<Region>| r.map(|r| r.rects().iter().map(Rect::x).collect::<Vec<_>>());
        let mut history = History::default();
        assert_eq!(lefts(history.stale(at(0.0), 1)), Some(vec![0.0]));
        assert_eq!(lefts(history.stale(at(1000.0), 1)), Some(vec![1000.0]));
        assert_eq!(
            lefts(history.stale(at(2000.0), 3)),
            Some(vec![2000.0, 1000.0, 0.0])
        );
        assert_eq!(lefts(history.stale(at(3000.0), 0)), None);
        assert_eq!(lefts(history.stale(at(4000.0), 6)), None);
    }

    #[test]
    fn pixels_are_whole_and_inside_the_viewport() {
        let r = Region::from(Rect::new(-5.0, 1.3, 20.0, 10.0));
        let px = r.to_pixels(1.5, Rect::new(0.0, 0.0, 100.0, 100.0));
        assert_eq!(px.rects(), [Rect::new(0.0, 1.0, 23.0, 16.0)]);
    }

    #[test]
    fn no_pixel_is_outside_the_window() {
        for scale in [1.1, 1.25, 1.35, 1.5, 1.75, 2.625] {
            for width in 1..4000_u16 {
                let width = f32::from(width);
                let logical = Rect::new(0.0, 0.0, width / scale, width / scale);
                let all = Region::from(logical).to_pixels(scale, logical);
                assert_eq!(all.rects(), [Rect::new(0.0, 0.0, width, width)]);
            }
        }
    }
}
