//! What the buffers of the window show, so that it can be painted over instead of
//! clearing a whole buffer.
//!
//! A GPU clears fast, but then has to fill in the colour before the buffer can be
//! shown. Where little was drawn, painting over that touches far fewer pixels.

use std::collections::VecDeque;

use super::batch::Batches;
use crate::color::Premultiplied;
use crate::geometry::Rect;

/// Frames remembered; window systems keep at most this many buffers.
const MAX_AGE: usize = 4;

/// The share of a window up to which painting over what it shows costs the GPU
/// less than clearing all of it.
const MAX_SHARE: f32 = 0.25;

/// A frame that was drawn as a whole.
#[derive(Debug)]
struct Frame {
    background: Premultiplied,
    /// What is not background, in logical pixels.
    marks: Vec<Rect>,
}

/// The last frames, newest first. One that was only drawn in part is `None`.
#[derive(Default)]
pub(crate) struct Drawn(VecDeque<Option<Frame>>);

impl Drawn {
    /// What has to be painted over in a buffer drawn `age` frames ago, or
    /// `None` if that is unknown or too much of the `window`.
    pub fn marks(&self, age: u32, background: Premultiplied, window: Rect) -> Option<&[Rect]> {
        let index = (age as usize).checked_sub(1)?;
        let frame = self.0.get(index)?.as_ref()?;
        let area: f32 = frame.marks.iter().map(Rect::area).sum();
        let known = frame.background == background && background.is_opaque();
        (known && area <= MAX_SHARE * window.area()).then_some(&frame.marks)
    }

    /// Records a frame that was drawn as a whole.
    pub fn add_whole(&mut self, batches: &mut Batches, background: Premultiplied) {
        let oldest = self.make_room();
        let old = oldest.map(|frame| frame.marks).unwrap_or_default();
        let marks = std::mem::replace(&mut batches.marks, old);
        self.0.push_front(Some(Frame { background, marks }));
    }

    /// Records a frame that was drawn in part.
    pub fn add_part(&mut self) {
        self.make_room();
        self.0.push_front(None);
    }

    fn make_room(&mut self) -> Option<Frame> {
        if self.0.len() < MAX_AGE {
            return None;
        }
        self.0.pop_back().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Color;

    const WINDOW: Rect = Rect::new(0.0, 0.0, 200.0, 1.0);
    const WHITE: Premultiplied = Premultiplied([255; 4]);

    /// Adds a frame with one mark of this width.
    fn add(drawn: &mut Drawn, width: f32) {
        let mut batches = Batches::default();
        batches.marks.push(Rect::new(0.0, 0.0, width, 1.0));
        drawn.add_whole(&mut batches, WHITE);
    }

    #[test]
    fn a_frame_is_found_by_its_age() {
        let mut drawn = Drawn::default();
        (1..=5).for_each(|n| add(&mut drawn, n as f32));
        let width = |age| {
            let marks = drawn.marks(age, WHITE, WINDOW);
            marks.map(|marks| marks[0].width())
        };
        assert_eq!(
            [0, 1, 2, 4, 5].map(width),
            [None, Some(5.0), Some(4.0), Some(2.0), None]
        );
    }

    #[test]
    fn only_little_on_the_same_background_is_painted_over() {
        let mut drawn = Drawn::default();
        add(&mut drawn, 51.0);
        assert!(drawn.marks(1, WHITE, WINDOW).is_none());
        add(&mut drawn, 50.0);
        assert!(drawn.marks(1, WHITE, WINDOW).is_some());
        assert!(drawn.marks(1, Color::BLACK.into(), WINDOW).is_none());
        drawn.add_part();
        assert!(drawn.marks(1, WHITE, WINDOW).is_none());
        assert!(drawn.marks(2, WHITE, WINDOW).is_some());
    }
}
