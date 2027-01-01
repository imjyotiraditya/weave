//! Outlines around what each frame draws again.

use std::cell::Cell;

use web_time::Instant;

use crate::color::Color;
use crate::geometry::{Corners, Point, Rect};
use crate::graphics::batch::Batches;
use crate::graphics::mesh::{Fill, Mesh};
use crate::graphics::region::Region;
use crate::graphics::shape::{add_box, outlined};
use crate::tree::with_tree;

/// Seconds until an outline is gone.
const FADE: f32 = 0.4;
const WIDTH: f32 = 2.0;

thread_local! {
    static COLOR: Cell<Option<Color>> = const { Cell::new(None) };
}

/// Outlines in this colour what each frame draws again, to find what does so
/// too often. The outlines fade, which takes frames of its own. `None` stops it.
///
/// ```no_run
/// ruthless::outline_redraws(Some(ruthless::Color::hex(0xff3b30)));
/// ```
pub fn outline_redraws(color: Option<Color>) {
    COLOR.set(color);
    with_tree(|t| t.frame_requested = true);
}

struct Outline {
    /// In physical pixels.
    rect: Rect,
    since: Instant,
}

/// The outlines on the window.
#[derive(Default)]
pub(crate) struct Outlines(Vec<Outline>);

impl Outlines {
    /// Outlines `damage` and returns it with the outlines that change.
    pub fn follow(&mut self, damage: Region, now: Instant) -> Region {
        let mut changed = damage;
        self.0.iter().for_each(|o| changed.add(o.rect));
        if COLOR.get().is_none() {
            self.0.clear();
            return changed;
        }
        self.0.retain(|o| {
            let replaced = damage.rects().iter().any(|r| r.covers(&o.rect));
            !replaced && now.duration_since(o.since).as_secs_f32() < FADE
        });
        let new = damage.rects().iter();
        self.0.extend(new.map(|&rect| Outline { rect, since: now }));
        changed
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Draws them where they are inside `area`, which is in logical pixels.
    pub fn draw(&self, area: Rect, scale: f32, now: Instant, batches: &mut Batches) {
        let Some(color) = COLOR.get() else {
            return;
        };
        let rings = outlined(WIDTH, 1.0 / scale);
        for outline in &self.0 {
            let rect = outline.rect.scale(1.0 / scale);
            if rect.intersects(&area) {
                let left = 1.0 - now.duration_since(outline.since).as_secs_f32() / FADE;
                let mut mesh = Mesh::default();
                let fill = Fill::solid(color);
                add_box(&mut mesh, rect, Corners::default(), &rings, scale, fill);
                batches.push(area, &mesh, Point::ZERO, left.clamp(0.0, 1.0));
                batches.marks.push(rect);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn an_outline_is_drawn_over_once_it_has_faded() {
        let changed = Rect::new(10.0, 10.0, 50.0, 50.0);
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let mut outlines = Outlines::default();
        outline_redraws(Some(Color::BLACK));
        outlines.follow(changed.into(), start);
        for ms in [100, 500] {
            let damage = outlines.follow(Region::default(), after(ms));
            assert_eq!(damage.rects(), [changed]);
        }
        assert!(outlines.is_empty());
        assert!(outlines.follow(Region::default(), after(600)).is_empty());
    }

    #[test]
    fn outlines_end_when_they_are_turned_off() {
        let changed = Rect::new(10.0, 10.0, 50.0, 50.0);
        let mut outlines = Outlines::default();
        outline_redraws(Some(Color::BLACK));
        outlines.follow(changed.into(), Instant::now());
        outline_redraws(None);
        let damage = outlines.follow(Region::default(), Instant::now());
        assert_eq!(damage.rects(), [changed]);
        assert!(outlines.is_empty());
    }
}
