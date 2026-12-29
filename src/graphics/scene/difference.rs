//! Finding the area where two drawings of a node differ.

use super::part::{Drawing, Painted, Part, glyph_rect};
use crate::geometry::{Point, Rect};
use crate::graphics::batch::RoundBox;
use crate::graphics::region::{self, Region};

/// Adds the area where `new` looks different from `old`.
pub fn add_difference(damage: &mut Region, old: &Painted, new: &Painted, scale: f32) {
    if old.placement != new.placement {
        damage.add(old.visible);
        damage.add(new.visible);
        return;
    }
    let (before, after) = (old.parts(), new.parts());
    for (a, b) in before.iter().zip(after) {
        add_part_difference(damage, a, b, &new.placement.clip, scale);
    }
    let shared = before.len().min(after.len());
    for part in before[shared..].iter().chain(&after[shared..]) {
        damage.add(part.visible);
    }
}

fn add_part_difference(damage: &mut Region, old: &Part, new: &Part, clip: &Rect, scale: f32) {
    let (a, b) = match (&old.drawing, &new.drawing) {
        (Drawing::Mesh(a), Drawing::Mesh(b)) => (a, b),
        (Drawing::Box(a), Drawing::Box(b)) if a.color == b.color && a.corners == b.corners => {
            return add_moved_sides(damage, a, b, new.offset, clip);
        }
        (Drawing::Text(a), Drawing::Text(b)) if a.color == b.color => {
            let (before, after) = (&a.glyphs, &b.glyphs);
            let shared = before.len().min(after.len());
            let pairs = before.iter().zip(after).filter(|(a, b)| a != b);
            let pairs = pairs.flat_map(|(a, b)| [a, b]);
            for glyph in pairs.chain(&before[shared..]).chain(&after[shared..]) {
                let area = glyph_rect(glyph).scale(1.0 / scale).translate(new.offset);
                damage.add(area.intersection(clip).unwrap_or_default());
            }
            return;
        }
        _ => {
            damage.add(old.visible);
            damage.add(new.visible);
            return;
        }
    };
    let comparable =
        a.texture == b.texture && a.vertices.len() == b.vertices.len() && a.indices == b.indices;
    if comparable && a.vertices == b.vertices {
        return;
    }
    let small = old.visible.union(&new.visible);
    if !comparable || region::is_small(&small) {
        damage.add(old.visible);
        damage.add(new.visible);
        return;
    }
    // Only some of a large shape may have changed, such as the ends of a bar.
    for triangle in b.triangles() {
        let corners = triangle.map(|i| (&a.vertices[i as usize], &b.vertices[i as usize]));
        if corners.iter().all(|(a, b)| a == b) {
            continue;
        }
        let changed = Rect::around(corners.into_iter().flat_map(|(a, b)| [a.pos, b.pos]));
        if let Some(changed) = changed.translate(new.offset).intersection(clip) {
            damage.add(changed);
        }
    }
}

/// Adds what differs between two boxes that look the same but for their size:
/// the area around the sides that moved, as far in as the corners reach.
fn add_moved_sides(damage: &mut Region, a: &RoundBox, b: &RoundBox, offset: Point, clip: &Rect) {
    let c = &a.corners;
    let reach = c
        .top_start
        .max(c.top_end)
        .max(c.bottom_start)
        .max(c.bottom_end)
        + 1.0;
    let all = a.rect.union(&b.rect);
    let across = |p: f32, q: f32| Rect::new(all.x(), p, all.width(), q - p);
    let along = |p: f32, q: f32| Rect::new(p, all.y(), q - p, all.height());
    // The lower and the higher place of a side, if it moved.
    let moved = |side: fn(&Rect) -> f32| {
        let (p, q) = (side(&a.rect), side(&b.rect));
        (p != q).then(|| (p.min(q), p.max(q)))
    };
    let changed = [
        moved(Rect::x).map(|(p, q)| along(p, q + reach)),
        moved(Rect::right).map(|(p, q)| along(p - reach, q)),
        moved(Rect::y).map(|(p, q)| across(p, q + reach)),
        moved(Rect::bottom).map(|(p, q)| across(p - reach, q)),
    ];
    for area in changed.into_iter().flatten() {
        if let Some(area) = area.translate(offset).intersection(clip) {
            damage.add(area);
        }
    }
}
