//! Triangles around one corner, which together make up a shape.

use super::Spot;

/// The outline of two triangles that share a side, one after the other, and
/// which corner of it is not one of `first`.
pub fn join(first: [u16; 3], next: [u16; 3]) -> Option<([u16; 4], u16)> {
    let [a, b, c] = first;
    match next {
        [p, q, d] if (p, q) == (a, c) => Some(([a, b, c, d], d)),
        [p, q, d] if (p, q) == (b, c) => Some(([a, b, d, c], d)),
        _ => None,
    }
}

/// Collects the outline of the fan that starts with the triangle `first` and
/// returns how many triangles of `rest` belong to it.
pub fn collect(
    first: [u16; 3],
    rest: &[[u16; 3]],
    same: impl Fn(u16) -> bool,
    outline: &mut Vec<u16>,
) -> usize {
    outline.clear();
    outline.extend(first);
    let [a, b, mut last] = first;
    // The middle of the fan is the first or the second corner of them all.
    let next = |t: &[u16; 3], last: u16| match *t {
        [middle, before, next] if middle == a && before == last => Some(next),
        [before, middle, next] if middle == b && before == last => Some(next),
        _ => None,
    };
    let around_first = rest.first().is_some_and(|t| t[0] == a);
    if !around_first {
        // The same triangle, starting with the middle.
        outline.clear();
        outline.extend([b, a, last]);
    }
    let mut count = 0;
    for triangle in rest {
        match next(triangle, last) {
            Some(corner) if same(corner) && (triangle[0] == a) == around_first => {
                outline.push(corner);
                last = corner;
                count += 1;
            }
            _ => break,
        }
    }
    count
}

/// Whether the outline always turns the same way, and once around.
pub fn is_convex(outline: &[Spot]) -> bool {
    let count = outline.len();
    let steps = (0..count).filter_map(|i| {
        let (p, q) = (outline[i], outline[(i + 1) % count]);
        (p != q).then(|| [q[0] - p[0], q[1] - p[1]])
    });
    let Some(mut before) = steps.clone().next_back() else {
        return false;
    };
    let (mut turn, mut vertical, mut reversals) = (0, 0, 0);
    for step in steps.clone().chain(steps.take(1)) {
        let new_turn = (before[0] * step[1] - before[1] * step[0]).signum();
        let backwards = new_turn == 0 && before[0] * step[0] + before[1] * step[1] < 0;
        if backwards || new_turn * turn < 0 {
            return false;
        }
        turn = if turn == 0 { new_turn } else { turn };
        let direction = step[1].signum();
        if direction != 0 {
            reversals += i32::from(direction * vertical < 0);
            vertical = direction;
        }
        before = step;
    }
    turn != 0 && reversals <= 2
}
